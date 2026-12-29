//! Protect snapshots in both directions at host boundaries. Only the
//! container is copied. Reference elements and mutable collections keep
//! their identity, including when a callback re-enters Meta.
use super::*;
use operations::{limits, wide};

impl Generator<'_> {
    pub(super) fn check_params(&self, f: &Function, w: &mut Writer) {
        if f.meta.exported {
            for p in &f.params {
                let name = local(&p.name.text);
                let checked = self.boundary(p.ty, &name, true);
                if name != checked {
                    w.line(format!("{name} = {checked};"));
                }
            }
        }
    }

    /// An immediate factory result has no alias to its outer storage.
    /// Nested snapshots and callbacks can still require a projection.
    pub(super) fn fresh_snapshot(&self, expr: &Expr) -> bool {
        let Node::Call {
            target: Target::Function(id),
            ..
        } = &expr.node
        else {
            return false;
        };
        matches!(
            self.module.function(id).meta.intrinsic,
            Some(
                Intrinsic::ListNew
                    | Intrinsic::SetNew
                    | Intrinsic::MapNew
                    | Intrinsic::ToList
                    | Intrinsic::ToMap
                    | Intrinsic::ToSet
            )
        ) && self
            .module
            .args(expr.ty)
            .iter()
            .all(|&item| self.boundary(item, "v", false) == "v")
    }

    pub(super) fn boundary(&self, ty: Ty, value: &str, incoming: bool) -> String {
        use Intrinsic::*;
        match self.module.kind(ty) {
            TyKind::Optional(inner) => {
                let checked = self.boundary(inner, "v", incoming);
                if checked != "v" {
                    return format!("(v => v === null ? null : {checked})({value})");
                }
            }
            TyKind::Function(sig) => {
                let params = sig
                    .params()
                    .iter()
                    .enumerate()
                    .map(|(i, _)| format!("arg{i}"))
                    .collect::<Vec<_>>();
                let args = sig
                    .params()
                    .iter()
                    .zip(&params)
                    .map(|(&ty, name)| self.boundary(ty, name, !incoming))
                    .collect::<Vec<_>>();
                let call = format!(
                    "{}fn({})",
                    if sig.is_async { "await " } else { "" },
                    args.join(", ")
                );
                let result = self.boundary(sig.result(), &call, incoming);
                let function = if incoming {
                    format!("__metaCallback({value})")
                } else {
                    value.to_owned()
                };
                if result != call || args != params {
                    return format!(
                        "(fn => {}({}) => {result})({function})",
                        async_prefix(sig.is_async),
                        params.join(", ")
                    );
                }
                return function;
            }
            TyKind::Named(n, args) => {
                let data = &self.module.types[n];
                match data.meta.intrinsic {
                    Some(op @ (List | MutableList | Map | MutableMap | Set | MutableSet)) => {
                        let mutable = matches!(op, MutableList | MutableMap | MutableSet);
                        if mutable && !incoming {
                            return value.to_owned();
                        }
                        let (kind, check) = match op {
                            List | MutableList => ("Array", self.boundary(args[0], "v", incoming)),
                            Map | MutableMap => {
                                let key = self.boundary(args[0], "v[0]", incoming);
                                let item = self.boundary(args[1], "v[1]", incoming);
                                ("globalThis.Map", format!("[{key}, {item}]"))
                            }
                            _ => ("globalThis.Set", self.boundary(args[0], "v", incoming)),
                        };
                        return format!("__metaValues({value}, {kind}, {mutable}, v => {check})");
                    }
                    Some(UnicodeScalar) if incoming => {
                        return format!("__metaUnicodeScalar({value})");
                    }
                    Some(StringIndex) if incoming => return format!("__metaInt32({value})"),
                    _ if data.meta.host
                        && data.meta.trusted
                        && native_name(&data.meta, n) == "Task"
                        && !args.is_empty() =>
                    {
                        let item = self.boundary(args[0], "v", incoming);
                        if item != "v" {
                            return format!("__metaTaskView({value}, v => {item})");
                        }
                    }
                    None if !data.meta.host && self.projects(ty) => {
                        let mut seen = self.projections.borrow_mut();
                        let index = seen
                            .iter()
                            .position(|&entry| entry == (ty, incoming))
                            .unwrap_or_else(|| {
                                seen.push((ty, incoming));
                                seen.len() - 1
                            });
                        return format!("__metaProject{index}({value})");
                    }
                    None if data.kind == Kind::Data
                        && !data.meta.host
                        && incoming
                        && !data.methods.contains_key(INIT) =>
                    {
                        let fields = data
                            .fields
                            .iter()
                            .map(|f| format!("v.{}", f.name.text))
                            .collect::<Vec<_>>()
                            .join(", ");
                        return format!("(v => v instanceof {n} ? v : new {n}({fields}))({value})");
                    }
                    _ => {}
                }
            }
            TyKind::Param(_) | TyKind::Projection(..) if incoming => {
                if self
                    .module
                    .interfaces(&ty)
                    .iter()
                    .any(|&t| self.module.intrinsic(t) == Some(MapKey))
                {
                    return format!("__metaKey({value})");
                }
                for view in self.module.interfaces(&ty) {
                    if self.module.intrinsic(view) == Some(Traversable)
                        && self.module.intrinsic(self.module.args(view)[0]) == Some(UnicodeScalar)
                    {
                        return format!(
                            r#"(v => typeof v === "string" ? __metaText(v) : v)({value})"#
                        );
                    }
                }
            }
            _ if incoming => {
                if matches!(ty, Ty::I8 | Ty::I16 | Ty::U16) || wide(ty) {
                    let (low, high) = limits(ty);
                    let check = if wide(ty) {
                        "__metaWide"
                    } else {
                        "__metaInteger"
                    };
                    return format!("{check}({value}, {low}, {high})");
                }
                if ty == Ty::TEXT {
                    return format!("__metaText({value})");
                }
                if ty.numeric() || ty == Ty::BOOL {
                    return format!("__meta{}({value})", self.module.name(ty));
                }
            }
            _ => {}
        }
        value.to_owned()
    }

    /// A non-generic record already protects its public fields. A generic
    /// field or enum payload can acquire a snapshot type at a concrete use.
    fn projects(&self, ty: Ty) -> bool {
        let Some(data) = self.module.nominal(ty) else {
            return false;
        };
        match data.kind {
            Kind::Data => {
                !data.type_params.is_empty()
                    && self.module.args(ty).iter().any(|&arg| self.snapshot(arg))
            }
            Kind::Enum => (0..data.cases.len()).any(|index| {
                self.module
                    .payload_types(ty, index)
                    .iter()
                    .any(|&field| self.snapshot(field))
            }),
            _ => false,
        }
    }

    pub(super) fn snapshot(&self, ty: Ty) -> bool {
        let ty = self.module.tcx.required(ty);
        match self.module.intrinsic(ty) {
            Some(Intrinsic::List | Intrinsic::Map | Intrinsic::Set) => true,
            Some(_) => false,
            None => self.projects(ty),
        }
    }

    pub(super) fn projectors(&self, w: &mut Writer) {
        let mut index = 0;
        // A payload can itself require another projection. Assign each
        // specialization a stable ID before following those dependencies.
        loop {
            let Some((ty, incoming)) = self.projections.borrow().get(index).copied() else {
                break;
            };
            let data = self.module.nominal(ty).unwrap();
            let name = &data.name.text;
            w.open(format!("function __metaProject{index}(value)"));
            if data.kind == Kind::Enum {
                for (i, case) in data.cases.iter().enumerate() {
                    let mut updates = Vec::new();
                    for (j, field) in self.module.payload_types(ty, i).into_iter().enumerate() {
                        let key = case.key(j);
                        let read = format!("value.{key}");
                        let checked = self.boundary(field, &read, incoming);
                        if checked != read {
                            updates.push(format!("[{}]: {checked}", quote(&key)));
                        }
                    }
                    if !updates.is_empty() {
                        w.line(format!(
                            "if (value.tag === {}) return Object.freeze({{ ...value, {} }});",
                            quote(&case.name.text),
                            updates.join(", ")
                        ));
                    }
                }
                w.line("return value;");
            } else {
                if incoming && !data.methods.contains_key(INIT) {
                    let fields = data
                        .fields
                        .iter()
                        .map(|f| format!("value.{}", f.name.text))
                        .collect::<Vec<_>>()
                        .join(", ");
                    w.line(format!(
                        "if (!(value instanceof {name})) value = new {name}({fields});"
                    ));
                }
                let subst = self.module.member_subst(ty, ty);
                let updates = data
                    .fields
                    .iter()
                    .enumerate()
                    .filter_map(|(i, field)| {
                        let concrete = self.module.tcx.substitute(field.ty, &subst);
                        if concrete == field.ty
                            || field.meta.access == Access::Private
                            || !self.snapshot(concrete)
                        {
                            return None;
                        }
                        let projected = self.boundary(
                            concrete,
                            &format!("value.{}", field.name.text),
                            incoming,
                        );
                        Some(format!("{i}: {projected}"))
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                w.line(format!(
                    "return new {name}(__metaReplace_{name}, value, {{{updates}}});"
                ));
            }
            w.close();
            index += 1;
        }
    }
}

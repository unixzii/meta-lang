use super::*;

impl Generator<'_> {
    fn return_type(&mut self, ty: Ty, is_async: bool) -> String {
        let result = self.ts(&ty);
        if is_async {
            format!("Promise<{result}>")
        } else {
            result
        }
    }

    fn ts(&mut self, ty: &Ty) -> String {
        match self.module.kind(*ty) {
            TyKind::Unit => "void".into(),
            TyKind::Bool => "boolean".into(),
            TyKind::I32 | TyKind::U8 | TyKind::F32 | TyKind::F64 => "number".into(),
            TyKind::Text => "string".into(),
            TyKind::Param(n) => n.to_owned(),
            TyKind::Projection(base, name) => {
                let receiver = if matches!(self.module.kind(base), TyKind::Named(n, _) if self.module.types[n].kind == Kind::Interface)
                {
                    "this".to_owned()
                } else {
                    self.ts(&base)
                };
                format!("{receiver}[typeof __meta_{name}]")
            }
            TyKind::Named(n, args) => {
                let params = args.iter().map(|ty| self.ts(ty)).collect::<Vec<_>>();
                format!("{}{}", self.type_name(n), generic_list(&params))
            }
            TyKind::Function(sig) => {
                let params = sig
                    .params()
                    .iter()
                    .enumerate()
                    .map(|(i, ty)| format!("arg{i}: {}", self.ts(ty)))
                    .collect::<Vec<_>>();
                format!(
                    "(({}) => {})",
                    params.join(", "),
                    self.return_type(sig.result(), sig.is_async)
                )
            }
            TyKind::Optional(inner) => format!("{} | null", self.ts(&inner)),
        }
    }

    fn ts_bound(&self, param: Ty, bound: Option<String>) -> Option<String> {
        if !self.module.tcx.requires(param, Capability::MapKey) {
            return bound;
        }
        let keys = "string | number | boolean";
        Some(match bound {
            Some(interface) => format!("{interface} & ({keys})"),
            None => keys.to_owned(),
        })
    }

    fn ts_parameter(&self, name: &str, param: Ty, bound: Option<String>) -> String {
        match self.ts_bound(param, bound) {
            Some(bound) => format!("{name} extends {bound}"),
            None => name.to_owned(),
        }
    }

    fn ts_nominal_parameters(&self, data: &Nominal) -> String {
        generic_list(
            &data
                .generics
                .iter()
                .zip(&data.type_params)
                .map(|(name, &param)| self.ts_parameter(name, param, None))
                .collect::<Vec<_>>(),
        )
    }

    fn ts_generics(&mut self, f: &Function, subst: &Substitution) -> String {
        generic_list(
            &f.generics
                .iter()
                .zip(&f.type_params)
                .map(|(n, &param)| {
                    let bound = f
                        .bounds
                        .get(n)
                        .map(|b| self.ts(&self.module.tcx.substitute(*b, subst)));
                    self.ts_parameter(n, param, bound)
                })
                .collect::<Vec<_>>(),
        )
    }

    fn ts_params(&mut self, f: &Function, subst: &Substitution) -> String {
        f.params
            .iter()
            .map(|p| {
                let ty = self.ts(&self.module.tcx.substitute(p.ty, subst));
                let ty = if p.inout {
                    format!("__metaInout<{ty}>")
                } else {
                    ty
                };
                format!("{}: {ty}", local(&p.name.text))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn ts_method(&mut self, f: &Function, subst: &Substitution, w: &mut Writer) {
        let name = if f.overrides {
            self.method(f)
        } else {
            self.dispatch.name(f).to_owned()
        };
        let result = self.module.tcx.substitute(f.result, subst);
        w.line(format!(
            "{}{name}{}({}): {};",
            access(&f.meta),
            self.ts_generics(f, subst),
            self.ts_params(f, subst),
            self.return_type(result, f.is_async)
        ));
    }

    fn ts_properties(&mut self, data: &Nominal, subst: &Substitution, w: &mut Writer) {
        for (key, item) in &data.associated {
            let ty = if data.kind == Kind::Interface {
                item.bound
            } else {
                Some(item.ty)
            };
            let value = ty.map(|t| self.ts(&self.module.tcx.substitute(t, subst)));
            let value = if data.kind == Kind::Interface {
                self.ts_bound(item.ty, value)
            } else {
                value
            }
            .unwrap_or_else(|| "unknown".into());
            w.line(format!("readonly [__meta_{key}]: {value};"));
        }
        for field in data.fields.iter().filter(|f| f.meta.exported) {
            let readonly = if field.mutable { "" } else { "readonly " };
            w.line(format!(
                "{}{readonly}{}: {};",
                access(&field.meta),
                field.name.text,
                self.ts(&self.module.tcx.substitute(field.ty, subst))
            ));
        }
    }

    // TypeScript allows a polymorphic 'this' only inside the body, never
    // in an extends clause. Expand parents with dependent type arguments.
    fn projected(&self, ty: Ty) -> bool {
        matches!(self.module.kind(ty), TyKind::Projection(..))
            || self.module.args(ty).iter().any(|&arg| self.projected(arg))
    }

    fn inherited_members(&mut self, data: &Nominal, expand: bool, w: &mut Writer) {
        let views = self.module.interfaces(&data.ty);
        // A derived overload replaces the entire inherited property in TS.
        // Repeat all shared signatures when retaining the extends clause.
        let mut names = BTreeSet::new();
        let mut shared = BTreeSet::new();
        if !expand {
            for view in std::iter::once(&data.ty).chain(&views) {
                let parent = &self.module.types[self.module.name(*view)];
                for method in parent.methods.values() {
                    let name = self.dispatch.name(method).to_owned();
                    if !names.insert(name.clone()) {
                        shared.insert(name);
                    }
                }
            }
        }
        for view in views {
            let parent = &self.module.types[self.module.name(view)];
            let subst = self.module.member_subst(view, data.ty);
            if expand {
                self.ts_properties(parent, &subst, w);
            }
            for f in parent.methods.values() {
                if expand || shared.contains(self.dispatch.name(f)) {
                    self.ts_method(f, &subst, w);
                }
            }
        }
    }

    fn enum_declaration(&mut self, data: &Nominal, w: &mut Writer) {
        let name = &data.name.text;
        let generic = self.ts_nominal_parameters(data);
        let tagged = data.has_payload();
        let mut variants = Vec::new();
        w.open(format!("export const {name}:"));
        for case in &data.cases {
            let key = quote(&case.name.text);
            let mut fields = vec![format!("readonly tag: {key}")];
            let mut args = Vec::new();
            for (i, field) in case.fields.iter().enumerate() {
                let ty = self.ts(&field.ty);
                fields.push(format!("readonly {}: {ty}", case.key(i)));
                args.push(format!("arg{i}: {ty}"));
            }
            let variant = if tagged {
                format!("{{ {} }}", fields.join("; "))
            } else {
                key
            };
            let factory = if args.is_empty() {
                String::new()
            } else {
                format!("{generic}({}) => ", args.join(", "))
            };
            w.line(format!("readonly {}: {factory}{variant};", case.name.text));
            variants.push(variant);
        }
        w.close();
        w.line(format!(
            "export type {name}{generic} = {};",
            variants.join(" | ")
        ));
    }

    pub fn declarations(&mut self) -> String {
        let mut w = Writer::new(2);
        let empty = Substitution::new();
        if self
            .module
            .functions()
            .any(|f| f.meta.exported && f.params.iter().any(|p| p.inout))
        {
            w.line("type __metaInout<T> = { value: T };");
        }
        let names = self
            .module
            .types
            .values()
            .filter(|d| d.meta.exported)
            .flat_map(|d| d.associated.keys())
            .collect::<BTreeSet<_>>();
        for name in names {
            w.line(format!("declare const __meta_{name}: unique symbol;"));
        }
        for data in self.module.types.values().filter(|d| d.meta.exported) {
            let name = &data.name.text;
            if data.kind == Kind::Enum {
                self.enum_declaration(data, &mut w);
                w.blank();
                continue;
            }
            let interface = data.kind == Kind::Interface;
            let kind = if interface { "interface" } else { "class" };
            let base = data
                .base
                .as_ref()
                .map(|b| format!(" extends {}", self.type_name(b)))
                .unwrap_or_default();
            let mut header = format!(
                "export {kind} {name}{}{base}",
                self.ts_nominal_parameters(data)
            );
            let expand = interface && data.interfaces.iter().any(|&t| self.projected(t));
            if !expand && !data.interfaces.is_empty() {
                header.push_str(if interface {
                    " extends "
                } else {
                    " implements "
                });
                header.push_str(
                    &data
                        .interfaces
                        .iter()
                        .map(|t| self.ts(t))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
            w.open(header);
            if !interface && data.methods.contains_key(INIT) {
                let mut constructor = false;
                for init in data
                    .methods
                    .overloads(INIT)
                    .iter()
                    .filter(|f| f.meta.exported)
                {
                    let params = self.ts_params(init, &empty);
                    if let Some(entry) = &init.meta.js_name {
                        let generic = self.ts_nominal_parameters(data);
                        let args = generic_list(&data.generics);
                        w.line(format!("static {entry}{generic}({params}): {name}{args};"));
                    } else {
                        constructor = true;
                        w.line(format!("{}constructor({params});", access(&init.meta)));
                    }
                }
                if !constructor {
                    w.line("private constructor();");
                }
            } else if !interface {
                let (access, params) = if data.kind == Kind::Struct {
                    (
                        "",
                        data.fields
                            .iter()
                            .map(|f| format!("{}: {}", local(&f.name.text), self.ts(&f.ty)))
                            .collect::<Vec<_>>()
                            .join(", "),
                    )
                } else {
                    ("", String::new())
                };
                w.line(format!("{access}constructor({params});"));
            }
            self.ts_properties(data, &empty, &mut w);
            for f in data
                .methods
                .values()
                .filter(|f| f.meta.exported && !f.is_init())
            {
                self.ts_method(f, &empty, &mut w);
            }
            if interface && !data.interfaces.is_empty() {
                self.inherited_members(data, expand, &mut w);
            }
            w.close();
            w.blank();
        }
        for f in self.module.functions.values().filter(|f| f.meta.exported) {
            w.line(format!(
                "export function {}{}({}): {};",
                self.dispatch.name(f).to_owned(),
                self.ts_generics(f, &empty),
                self.ts_params(f, &empty),
                self.return_type(f.result, f.is_async)
            ));
        }
        w.finish()
    }
}

fn access(meta: &Metadata) -> &'static str {
    match meta.access {
        Access::Protected => "protected ",
        Access::Private => "private ",
        Access::Public => "",
    }
}

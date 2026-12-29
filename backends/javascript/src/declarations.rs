use super::*;

impl Generator<'_> {
    fn return_type(&self, ty: Ty, is_async: bool) -> String {
        let result = self.ts(&ty);
        if is_async {
            format!("Promise<{result}>")
        } else {
            result
        }
    }

    fn ts(&self, ty: &Ty) -> String {
        match self.module.kind(*ty) {
            TyKind::Unit => "void".into(),
            TyKind::Bool => "boolean".into(),
            TyKind::I64 | TyKind::U64 => "bigint".into(),
            TyKind::I8
            | TyKind::I16
            | TyKind::I32
            | TyKind::U8
            | TyKind::U16
            | TyKind::U32
            | TyKind::F32
            | TyKind::F64 => "number".into(),
            TyKind::Text => "string".into(),
            TyKind::Param("Self") => "this".into(),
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
                let name = match self.module.intrinsic(*ty) {
                    Some(Intrinsic::List) => "ReadonlyArray",
                    Some(Intrinsic::MutableList) => "Array",
                    Some(Intrinsic::Map) => "ReadonlyMap",
                    Some(Intrinsic::MutableMap) => "Map",
                    Some(Intrinsic::Set) => "ReadonlySet",
                    Some(Intrinsic::MutableSet) => "Set",
                    Some(Intrinsic::StringIndex | Intrinsic::UnicodeScalar) => {
                        return "number".into();
                    }
                    _ => &self.type_name(n),
                };
                format!("{name}{}", generic_list(&params))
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

    fn ts_bound(&self, param: Ty, subst: &Substitution) -> Option<String> {
        let bounds = self.module.bounds(param);
        let mut output = Vec::new();
        for view in bounds {
            let view = self.module.tcx.substitute(view, subst);
            let args = self
                .module
                .args(view)
                .iter()
                .map(|ty| self.ts(ty))
                .collect::<Vec<_>>();
            let ty = self.ts(&view);
            use Intrinsic::*;
            output.push(match self.module.intrinsic(view) {
                Some(MapKey) => "string | number | boolean | bigint".into(),
                Some(Equatable) => format!("string | number | boolean | bigint | {ty}"),
                Some(Comparable) => format!("string | number | bigint | {ty}"),
                Some(FloatingPoint) => format!("number | {ty}"),
                Some(Numeric | SignedNumeric | Integer | SignedInteger | UnsignedInteger) => format!("number | bigint | {ty}"),
                Some(ListLike) => format!("ReadonlyArray<{}> | {ty}", args[0]),
                Some(MapLike) => format!("ReadonlyMap<{}, {}> | {ty}", args[0], args[1]),
                Some(SetLike) => format!("ReadonlySet<{}> | {ty}", args[0]),
                Some(Traversable | Collection) => {
                    let item = &args[0];
                    let element = self.module.args(view)[0];
                    let generic = matches!(self.module.kind(element), TyKind::Param(_) | TyKind::Projection(..));
                    let mut choices = vec![format!("ReadonlyArray<{item}>")];
                    if generic || self.module.interfaces(&element).iter().any(|&t| self.module.intrinsic(t) == Some(MapKey)) {
                        choices.push(format!("ReadonlySet<{item}>"));
                    }
                    if self.module.types.values().any(|d| d.meta.intrinsic == Some(Map)) {
                        if generic {
                            choices.push(format!("({item} extends MapEntry<infer K, infer V> ? ReadonlyMap<K, V> : never)"));
                        } else if self.module.name(element) == "MapEntry" {
                            let pair = self.module.args(element);
                            choices.push(format!("ReadonlyMap<{}, {}>", self.ts(&pair[0]), self.ts(&pair[1])));
                        }
                    }
                    if self.module.intrinsic(view) == Some(Traversable) {
                        let iterable = self.module.types.values().find(|d| d.meta.intrinsic == Some(Iterable)).unwrap();
                        choices.push(format!("{}<{item}>", iterable.name.text));
                        if self.module.intrinsic(element) == Some(UnicodeScalar) {
                            choices.push("string".into());
                        } else if generic {
                            choices.push(format!("(number extends {item} ? string : never)"));
                        }
                    } else {
                        choices.push(ty);
                    }
                    choices.join(" | ")
                }
                _ => ty,
            });
        }
        match output.len() {
            0 => None,
            1 => output.pop(),
            _ => Some(
                output
                    .into_iter()
                    .map(|bound| format!("({bound})"))
                    .collect::<Vec<_>>()
                    .join(" & "),
            ),
        }
    }

    fn ts_parameter(&self, name: &str, param: Ty, subst: &Substitution) -> String {
        match self.ts_bound(param, subst) {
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
                .map(|(name, &param)| self.ts_parameter(name, param, &Substitution::new()))
                .collect::<Vec<_>>(),
        )
    }

    fn ts_generics(&self, f: &Function, subst: &Substitution) -> String {
        generic_list(
            &f.generics
                .iter()
                .zip(&f.type_params)
                .map(|(n, &param)| self.ts_parameter(n, param, subst))
                .collect::<Vec<_>>(),
        )
    }

    fn ts_params(&self, f: &Function, subst: &Substitution) -> String {
        f.params
            .iter()
            .map(|p| {
                let ty = self.ts(&self.module.tcx.substitute(p.ty, subst));
                format!("{}: {ty}", local(&p.name.text))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn ts_method(&self, f: &Function, subst: &Substitution, w: &mut Writer) {
        let name = if f.overrides {
            self.method(f)
        } else {
            self.dispatch.name(f).to_owned()
        };
        let result = self.module.tcx.substitute(f.result, subst);
        if f.meta.getter {
            w.line(format!(
                "{}readonly {name}: {};",
                access(&f.meta),
                self.ts(&result)
            ));
            return;
        }
        w.line(format!(
            "{}{name}{}({}): {};",
            access(&f.meta),
            self.ts_generics(f, subst),
            self.ts_params(f, subst),
            self.return_type(result, f.is_async)
        ));
    }

    fn ts_properties(&self, data: &Nominal, subst: &Substitution, w: &mut Writer) {
        for (key, item) in &data.associated {
            let value = if data.kind == Kind::Interface {
                self.ts_bound(item.ty, subst)
                    .unwrap_or_else(|| "unknown".into())
            } else {
                self.ts(&self.module.tcx.substitute(item.ty, subst))
            };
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

    fn inherited_members(&self, data: &Nominal, expand: bool, w: &mut Writer) {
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

    fn enum_declaration(&self, data: &Nominal, w: &mut Writer) {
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

    pub fn declarations(&self) -> String {
        let mut w = Writer::new(2);
        let empty = Substitution::new();
        let mut used = BTreeSet::new();
        let mut record = |ty| {
            for view in self.module.interfaces(&ty) {
                if let Some(op) = self.module.intrinsic(view) {
                    used.insert(op);
                }
            }
        };
        for d in self
            .module
            .types
            .values()
            .filter(|d| d.meta.exported && d.meta.intrinsic.is_none())
        {
            record(d.ty);
            for &t in &d.type_params {
                record(t);
            }
            for item in d.associated.values() {
                record(item.ty);
            }
        }
        for f in self
            .module
            .functions()
            .filter(|f| f.meta.exported && f.meta.intrinsic.is_none())
        {
            for &t in &f.type_params {
                record(t);
            }
        }
        if used.contains(&Intrinsic::Traversable) {
            used.insert(Intrinsic::Iterable);
            used.insert(Intrinsic::Iterator);
        }
        let visible = |d: &&Nominal| {
            d.meta.exported
                && !d.meta.host
                && d.meta.intrinsic.is_none_or(|op| {
                    d.kind == Kind::Interface && op != Intrinsic::MapKey && used.contains(&op)
                })
        };
        let names = self
            .module
            .types
            .values()
            .filter(visible)
            .flat_map(|d| d.associated.keys())
            .collect::<BTreeSet<_>>();
        for name in names {
            w.line(format!("declare const __meta_{name}: unique symbol;"));
        }
        for data in self.module.types.values().filter(visible) {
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
            let parents = data
                .interfaces
                .iter()
                .filter(|&&t| self.module.intrinsic(t) != Some(Intrinsic::MapKey))
                .collect::<Vec<_>>();
            if !expand && !parents.is_empty() {
                header.push_str(if interface {
                    " extends "
                } else {
                    " implements "
                });
                header.push_str(
                    &parents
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
                let (access, params) = if data.kind == Kind::Data {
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
        for f in self
            .module
            .functions
            .values()
            .filter(|f| f.meta.exported && f.meta.intrinsic.is_none() && !f.meta.host)
        {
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

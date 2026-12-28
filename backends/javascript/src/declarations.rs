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

    fn ts_params(&mut self, f: &Function) -> String {
        f.params
            .iter()
            .map(|p| format!("{}: {}", local(&p.name.text), self.ts(&p.ty)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    // A derived TypeScript interface replaces a property with its own
    // declaration. Repeat inherited signatures when the method is overloaded.
    fn inherited_overloads(&mut self, data: &Nominal, w: &mut Writer) {
        let mut names = BTreeSet::new();
        let mut shared = BTreeSet::new();
        let views = self.module.interfaces(&data.ty);
        for view in std::iter::once(&data.ty).chain(&views) {
            let parent = &self.module.types[self.module.name(*view)];
            for method in parent.methods.values() {
                let name = self.dispatch.name(method).to_owned();
                if !names.insert(name.clone()) {
                    shared.insert(name);
                }
            }
        }
        for view in views {
            let parent = &self.module.types[self.module.name(view)];
            let subst = parent
                .type_params
                .iter()
                .copied()
                .zip(self.module.args(view).iter().copied())
                .collect();
            for f in parent.methods.values() {
                let name = self.dispatch.name(f).to_owned();
                if shared.contains(&name) {
                    let params = f
                        .params
                        .iter()
                        .map(|p| {
                            let ty = self.module.tcx.substitute(p.ty, &subst);
                            format!("{}: {}", local(&p.name.text), self.ts(&ty))
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let result = self.module.tcx.substitute(f.result, &subst);
                    w.line(format!(
                        "{name}({params}): {};",
                        self.return_type(result, f.is_async)
                    ));
                }
            }
        }
    }

    fn enum_declaration(&mut self, data: &Nominal, w: &mut Writer) {
        let name = &data.name.text;
        let generic = generic_list(&data.generics);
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
            let mut header = format!("export {kind} {name}{}{base}", generic_list(&data.generics));
            if !data.interfaces.is_empty() {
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
                    let params = self.ts_params(init);
                    if let Some(entry) = &init.meta.js_name {
                        let generic = generic_list(&data.generics);
                        w.line(format!(
                            "static {entry}{generic}({params}): {name}{generic};"
                        ));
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
            for field in data.fields.iter().filter(|f| f.meta.exported) {
                let readonly = if field.mutable { "" } else { "readonly " };
                w.line(format!(
                    "{}{readonly}{}: {};",
                    access(&field.meta),
                    field.name.text,
                    self.ts(&field.ty)
                ));
            }
            for f in data
                .methods
                .values()
                .filter(|f| f.meta.exported && !f.is_init())
            {
                w.line(format!(
                    "{}{}({}): {};",
                    access(&f.meta),
                    if f.overrides {
                        self.method(f)
                    } else {
                        self.dispatch.name(f).to_owned()
                    },
                    self.ts_params(f),
                    self.return_type(f.result, f.is_async)
                ));
            }
            if interface && !data.interfaces.is_empty() {
                self.inherited_overloads(data, &mut w);
            }
            w.close();
            w.blank();
        }
        for f in self.module.functions.values().filter(|f| f.meta.exported) {
            w.line(format!(
                "export function {}{}({}): {};",
                self.dispatch.name(f).to_owned(),
                generic_list(
                    &f.generics
                        .iter()
                        .map(|n| match f.bounds.get(n) {
                            Some(bound) => format!("{n} extends {}", self.ts(bound)),
                            None => n.clone(),
                        })
                        .collect::<Vec<_>>()
                ),
                self.ts_params(f),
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

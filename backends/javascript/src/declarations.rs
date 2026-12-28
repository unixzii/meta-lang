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
            TyKind::I32 | TyKind::F64 => "number".into(),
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
            TyKind::Result(ok, err) => {
                self.features.result = true;
                format!("MetaRuntimeResult<{}, {}>", self.ts(&ok), self.ts(&err))
            }
        }
    }

    fn ts_params(&mut self, f: &Function) -> String {
        f.params
            .iter()
            .map(|p| format!("{}: {}", local(&p.name.text), self.ts(&p.ty)))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn declarations(&mut self) -> String {
        let mut w = Writer::new(2);
        for data in self.module.types.values().filter(|d| d.meta.exported) {
            let name = &data.name.text;
            if data.kind == Kind::Enum {
                w.open(format!("export const {name}:"));
                for case in &data.cases {
                    w.line(format!("readonly {case}: {};", quote(case)));
                }
                w.close();
                w.line(format!(
                    "export type {name} = typeof {name}[keyof typeof {name}];"
                ));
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
            if !interface {
                let (access, params) = if let Some(f) = data.constructor() {
                    (access(&f.meta), self.ts_params(f))
                } else if data.kind == Kind::Struct {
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
                    self.method(f),
                    self.ts_params(f),
                    self.return_type(f.result, f.is_async)
                ));
            }
            w.close();
            w.blank();
        }
        for f in self.module.functions.values().filter(|f| f.meta.exported) {
            w.line(format!(
                "export function {}{}({}): {};",
                f.id.name,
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

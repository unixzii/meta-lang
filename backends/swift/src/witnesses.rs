//! Swift specializes a requirement returning Item? to Int?? when Item is
//! Int?. Meta has one null. Keep the concrete API intact and provide a
//! protocol default through a private refinement only for affected members.
use super::*;

fn extra_layer(module: &Module, ty: Ty, subst: &Substitution) -> bool {
    matches!(module.kind(ty), TyKind::Optional(inner)
        if matches!(module.kind(module.tcx.substitute(inner, subst)), TyKind::Optional(_)))
}

impl Generator<'_> {
    pub(super) fn emit_optional_witnesses(&mut self, w: &mut Writer) {
        for data in
            self.module.types.values().filter(|d| {
                !d.meta.external && d.kind != Kind::Interface && !d.interfaces.is_empty()
            })
        {
            for view in self.module.interfaces(&data.ty) {
                let source = &self.module.types[self.module.name(view)];
                let subst = self.module.member_subst(view, data.ty);
                let lift = |t| extra_layer(self.module, t, &subst);
                let fields = source
                    .fields
                    .iter()
                    .filter(|f| lift(f.ty))
                    .collect::<Vec<_>>();
                let methods = source
                    .methods
                    .values()
                    .filter(|f| lift(f.result) || f.params.iter().any(|p| lift(p.ty)))
                    .collect::<Vec<_>>();
                if fields.is_empty() && methods.is_empty() {
                    continue;
                }
                self.features.optional = true;
                self.aliases = source
                    .generics
                    .iter()
                    .cloned()
                    .zip(self.associated(source))
                    .collect();
                let prefix = access(&source.meta);
                let adapter = format!("__metaOptional_{}_{}", data.name.text, source.name.text);
                let mut defaults = Writer::new(4);
                let mut witnesses = Writer::new(4);
                w.open(format!("protocol {adapter}: {}", ident(&source.name.text)));
                defaults.open(format!("extension {adapter}"));
                witnesses.open(format!("extension {}: {adapter}", ident(&data.name.text)));
                for field in fields {
                    let name = ident(&field.name.text);
                    let slot = format!("{adapter}_{}", field.name.text);
                    let ty = self.ty(&field.ty);
                    let accessors = if field.mutable { "get set" } else { "get" };
                    w.line(format!("var {slot}: {ty} {{ {accessors} }}"));
                    defaults.open(format!("{prefix}var {name}: {ty}"));
                    defaults.line(format!("get {{ self.{slot} }}"));
                    witnesses.open(format!("var {slot}: {ty}"));
                    witnesses.line(format!("get {{ __metaLift(self.{name}) }}"));
                    if field.mutable {
                        defaults.line(format!("set {{ self.{slot} = newValue }}"));
                        witnesses.line(format!("set {{ self.{name} = newValue ?? nil }}"));
                    }
                    defaults.close();
                    witnesses.close();
                }
                for f in methods {
                    let actual = self.module.implementation(data, f, &subst).unwrap();
                    let name = ident(&f.name.text);
                    let slot = format!("{adapter}_{}_{}", f.name.text, f.id.index);
                    w.line(self.named_signature(f, &slot, "", true, f.mutating));
                    defaults.open(self.named_signature(f, &name, prefix, false, f.mutating));
                    witnesses.open(self.named_signature(f, &slot, "", false, actual.mutating));
                    let mut pass = Vec::new();
                    let mut args = Vec::new();
                    for (i, param) in f.params.iter().enumerate() {
                        let p = ident(&param.name.text);
                        let marker = if param.inout { "&" } else { "" };
                        pass.push(format!("{marker}{p}"));
                        if !lift(param.ty) {
                            args.push(format!("{marker}{p}"));
                        } else if param.inout {
                            witnesses.line(format!("var __metaArg{i} = {p} ?? nil"));
                            witnesses.line(format!("defer {{ {p} = __metaLift(__metaArg{i}) }}"));
                            args.push(format!("&__metaArg{i}"));
                        } else {
                            args.push(format!("{p} ?? nil"));
                        }
                    }
                    if self.callers.contains(&f.id) {
                        pass.push("__metaIsolation: __metaIsolation".into());
                        args.push("__metaIsolation: __metaIsolation".into());
                    }
                    let effect = if f.is_async { "await " } else { "" };
                    defaults.line(format!("return {effect}self.{slot}({})", pass.join(", ")));
                    let call = format!(
                        "{effect}self.{}({})",
                        self.function_name(actual),
                        args.join(", ")
                    );
                    if lift(f.result) {
                        witnesses.line(format!("return __metaLift({call})"));
                    } else {
                        witnesses.line(format!("return {call}"));
                    }
                    defaults.close();
                    witnesses.close();
                }
                w.close();
                defaults.close();
                witnesses.close();
                w.line(defaults.finish());
                w.line(witnesses.finish());
                self.aliases.clear();
            }
        }
    }
}

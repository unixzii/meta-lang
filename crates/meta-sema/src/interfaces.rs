//! Validate the inheritance graph before using it for lookup or conversion.
use std::collections::{BTreeMap, BTreeSet};

use meta_ir::*;
use meta_syntax::Result;

use crate::declarations::public_type;

pub fn validate(module: &Module) -> Result<()> {
    let mut visited = BTreeSet::new();
    for ty in module.types.values() {
        check_cycle(module, ty, &mut BTreeSet::new(), &mut visited)?;
    }
    for ty in module.types.values().filter(|t| !t.interfaces.is_empty()) {
        let mut seen = BTreeMap::new();
        let mut members = BTreeSet::new();
        let span = ty.name.span;
        for interface in module.interfaces(&ty.ty()) {
            if ty.meta.exported {
                public_type(module, &interface, &ty.name)?;
            }
            let Ty::Named(name, args) = interface else {
                unreachable!()
            };
            if seen.insert(name.clone(), args.clone()).is_some() {
                return Err(
                    span.error(format!("conflicting specializations of interface '{name}'"))
                );
            }
            let parent = &module.types[&name];
            let subst = parent.generics.iter().cloned().zip(args).collect();
            for field in &parent.fields {
                let n = &field.name.text;
                if ty.kind == Kind::Interface {
                    if ty.field(n).is_some() || ty.methods.contains_key(n) || !members.insert(n) {
                        return Err(span.error(format!("ambiguous inherited requirement '{n}'")));
                    }
                } else {
                    let Some(actual) = ty.field(n) else {
                        return Err(span.error(format!("missing field '{n}' required by '{name}'")));
                    };
                    if actual.meta.access != Access::Public
                        || (field.mutable && !actual.mutable)
                        || field.ty.substitute(&subst) != actual.ty
                    {
                        return Err(actual
                            .name
                            .span
                            .error(format!("field does not satisfy '{name}.{n}'")));
                    }
                }
            }
            for (n, method) in &parent.methods {
                if ty.kind == Kind::Interface {
                    if ty.field(n).is_some() || ty.methods.contains_key(n) || !members.insert(n) {
                        return Err(span.error(format!("ambiguous inherited requirement '{n}'")));
                    }
                } else {
                    let Some(actual) = ty.methods.get(n) else {
                        return Err(
                            span.error(format!("missing method '{n}' required by '{name}'"))
                        );
                    };
                    if actual.meta.access != Access::Public
                        || actual.inline
                        || actual.overrides
                        || actual.result != method.result.substitute(&subst)
                        || actual
                            .params
                            .iter()
                            .map(|p| p.ty.clone())
                            .ne(method.params.iter().map(|p| p.ty.substitute(&subst)))
                    {
                        return Err(actual
                            .name
                            .span
                            .error(format!("method does not satisfy '{name}.{n}'")));
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_cycle<'a>(
    module: &'a Module,
    data: &'a Nominal,
    active: &mut BTreeSet<&'a str>,
    visited: &mut BTreeSet<&'a str>,
) -> Result<()> {
    if visited.contains(data.name.text.as_str()) {
        return Ok(());
    }
    if !active.insert(&data.name.text) {
        return Err(data.name.span.error("interface inheritance cycle"));
    }
    for parent in &data.interfaces {
        check_cycle(module, &module.types[parent.name()], active, visited)?;
    }
    active.remove(data.name.text.as_str());
    visited.insert(&data.name.text);
    Ok(())
}

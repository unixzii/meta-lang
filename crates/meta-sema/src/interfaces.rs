//! Validate the inheritance graph before using it for lookup or conversion.
use std::collections::{BTreeMap, BTreeSet};

use meta_ir::*;
use meta_syntax::Result;

use crate::declarations::public_type;

pub fn validate_graph(module: &Module) -> Result<()> {
    let mut visited = BTreeSet::new();
    for ty in module.types.values() {
        check_cycle(module, ty, &mut BTreeSet::new(), &mut visited)?;
    }
    Ok(())
}

pub fn validate(module: &Module) -> Result<()> {
    for ty in module.types.values().filter(|t| !t.interfaces.is_empty()) {
        let mut associated = BTreeSet::new();
        let mut seen = BTreeMap::new();
        let mut members = BTreeSet::new();
        let mut signatures = BTreeSet::new();
        let span = ty.name.span;
        for interface in module.interfaces(&ty.ty) {
            if ty.meta.exported {
                public_type(module, &interface, &ty.name)?;
            }
            let TyKind::Named(name, _) = module.kind(interface) else {
                unreachable!()
            };
            if seen.insert(name, interface).is_some() {
                return Err(
                    span.error(format!("conflicting specializations of interface '{name}'"))
                );
            }
            let parent = &module.types[name];
            let subst = module.member_subst(interface, ty.ty);
            for (key, requirement) in &parent.associated {
                if ty.kind == Kind::Interface {
                    if ty.associated.contains_key(key) || !associated.insert(key) {
                        return Err(
                            span.error(format!("ambiguous inherited associated type '{key}'"))
                        );
                    }
                    continue;
                }
                let Some(actual) = ty.associated.get(key) else {
                    return Err(span.error(format!(
                        "missing associated type '{key}' required by '{name}'"
                    )));
                };
                if let Some(bound) = requirement.bound {
                    let expected = module.tcx.substitute(bound, &subst);
                    if !crate::satisfies(module, actual.ty, expected) {
                        return Err(actual.name.span.error(format!(
                            "associated type '{key}' does not satisfy {}",
                            module.describe(expected)
                        )));
                    }
                }
            }
            for field in &parent.fields {
                let n = &field.name.text;
                if ty.kind == Kind::Interface {
                    if ty.field(n).is_some()
                        || ty.methods.contains_key(n)
                        || signatures.iter().any(|(name, _)| *name == n)
                        || !members.insert(n)
                    {
                        return Err(span.error(format!("ambiguous inherited requirement '{n}'")));
                    }
                } else {
                    let Some(actual) = ty.field(n) else {
                        return Err(span.error(format!("missing field '{n}' required by '{name}'")));
                    };
                    if actual.meta.access != Access::Public
                        || (field.mutable && !actual.mutable)
                        || module.tcx.substitute(field.ty, &subst) != actual.ty
                    {
                        return Err(actual
                            .name
                            .span
                            .error(format!("field does not satisfy '{name}.{n}'")));
                    }
                }
            }
            for method in parent.methods.values() {
                let n = &method.id.name;
                if ty.kind == Kind::Interface {
                    let params = method
                        .params
                        .iter()
                        .map(|p| (p.inout, module.tcx.substitute(p.ty, &subst)))
                        .collect::<Vec<_>>();
                    if ty.field(n).is_some()
                        || members.contains(n)
                        || module.implementation(ty, method, &subst).is_some()
                        || !signatures.insert((n, params))
                    {
                        return Err(span.error(format!("ambiguous inherited requirement '{n}'")));
                    }
                } else {
                    let Some(actual) = module.implementation(ty, method, &subst) else {
                        if ty.methods.contains_key(n) {
                            return Err(span.error(format!("method does not satisfy '{name}.{n}'")));
                        }
                        return Err(
                            span.error(format!("missing method '{n}' required by '{name}'"))
                        );
                    };
                    let mut subst = subst.clone();
                    subst.extend(
                        method
                            .type_params
                            .iter()
                            .copied()
                            .zip(actual.type_params.iter().copied()),
                    );
                    if actual.meta.access != Access::Public
                        || (actual.mutating && !method.mutating)
                        || !method.generics.iter().zip(&actual.generics).all(|(a, b)| {
                            method
                                .bounds
                                .get(a)
                                .map(|t| module.tcx.substitute(*t, &subst))
                                == actual.bounds.get(b).copied()
                        })
                        || method
                            .type_params
                            .iter()
                            .zip(&actual.type_params)
                            .any(|(&a, &b)| {
                                module.tcx.requires(a, Capability::MapKey)
                                    != module.tcx.requires(b, Capability::MapKey)
                            })
                        || actual.inline
                        || actual.overrides
                        || actual.is_async != method.is_async
                        || actual.result != module.tcx.substitute(method.result, &subst)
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
        check_cycle(module, &module.types[module.name(*parent)], active, visited)?;
    }
    active.remove(data.name.text.as_str());
    visited.insert(&data.name.text);
    Ok(())
}

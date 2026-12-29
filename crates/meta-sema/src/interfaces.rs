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

/// Intrinsic interfaces impose obligations on each concrete conformer,
/// including those reached through ordinary user refinements. An interface
/// declaration itself merely forwards the obligation to its conformers.
fn validate_restricted(module: &Module, ty: &Nominal, views: &[Ty]) -> Result<()> {
    if ty.kind == Kind::Interface {
        return Ok(());
    }
    let span = ty.name.span;
    for &view in views {
        match module.intrinsic(view) {
            Some(Intrinsic::MapKey)
                if !ty.ty.numeric() && !matches!(ty.ty, Ty::TEXT | Ty::BOOL) =>
            {
                return Err(
                    span.error("only supported scalar representations can conform to MapKey")
                );
            }
            Some(Intrinsic::Traversable) => {
                let element = module.args(view)[0];
                let supplied = match ty.meta.intrinsic {
                    Some(
                        Intrinsic::List
                        | Intrinsic::MutableList
                        | Intrinsic::Set
                        | Intrinsic::MutableSet,
                    ) => ty.type_params[0] == element,
                    Some(Intrinsic::Map | Intrinsic::MutableMap) => ty.fields.iter().any(|field| {
                        field.meta.intrinsic == Some(Intrinsic::MapEntries)
                            && module.args(field.ty).first() == Some(&element)
                    }),
                    Some(Intrinsic::Text) => {
                        module.intrinsic(element) == Some(Intrinsic::UnicodeScalar)
                    }
                    _ => views.iter().any(|&p| {
                        module.intrinsic(p) == Some(Intrinsic::Iterable)
                            && module.args(p)[0] == element
                    }),
                };
                if !supplied {
                    return Err(span.error(format!(
                        "missing traversal implementation for '{}'; conform to Iterable<{}>",
                        module.describe(view),
                        module.describe(element)
                    )));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn validate(module: &Module) -> Result<()> {
    for ty in module.types.values().filter(|t| !t.interfaces.is_empty()) {
        let mut associated = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut members = BTreeSet::new();
        let mut signatures = BTreeSet::new();
        let mut canonical_params = BTreeMap::new();
        let span = ty.name.span;
        let views = module.interfaces(&ty.ty);
        for &view in &views {
            let name = module.name(view);
            if !seen.insert(name) {
                return Err(
                    span.error(format!("conflicting specializations of interface '{name}'"))
                );
            }
        }
        validate_restricted(module, ty, &views)?;
        for interface in views {
            if ty.meta.exported {
                public_type(module, &interface, &ty.name)?;
            }
            let TyKind::Named(name, _) = module.kind(interface) else {
                unreachable!()
            };
            let parent = &module.types[name];
            let subst = module.member_subst(interface, module.self_type(ty));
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
                for &bound in &requirement.bounds {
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
                        if !field.mutable
                            && ty.methods.get(n).is_some_and(|getter| {
                                getter.meta.getter
                                    && getter.meta.access == Access::Public
                                    && getter.result == module.tcx.substitute(field.ty, &subst)
                            })
                        {
                            continue;
                        }
                        return Err(span.error(format!("missing field '{n}' required by '{name}'")));
                    };
                    if actual.meta.access != Access::Public
                        || actual.meta.is_static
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
                    // Generic requirements are equivalent under a positional
                    // renaming of their local type parameters.
                    let canonical = canonical_params
                        .entry(method.type_params.len())
                        .or_insert(&method.type_params);
                    let mut signature = subst.clone();
                    signature.extend(
                        method
                            .type_params
                            .iter()
                            .copied()
                            .zip(canonical.iter().copied()),
                    );
                    let params = method
                        .params
                        .iter()
                        .map(|p| module.tcx.substitute(p.ty, &signature))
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
                        || actual.meta.getter != method.meta.getter
                        || method
                            .type_params
                            .iter()
                            .zip(&actual.type_params)
                            .any(|(&a, &b)| {
                                let expected: BTreeSet<_> = module
                                    .bounds(a)
                                    .iter()
                                    .map(|&ty| module.tcx.substitute(ty, &subst))
                                    .collect();
                                let supplied: BTreeSet<_> = module.bounds(b).into_iter().collect();
                                expected != supplied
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

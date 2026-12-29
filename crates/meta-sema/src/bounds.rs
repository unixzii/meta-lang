//! Solve the constraints contributed by complete declaration signatures.
//! Bodies, overload trials and explicit calls can only consult this solution.
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use meta_ir::*;
use meta_syntax::{Result, Span};

struct Edge {
    actual: Ty,
    subst: Rc<Substitution>,
    span: Span,
}

#[derive(Default)]
pub(super) struct Requirements {
    uses: RefCell<BTreeMap<Ty, Vec<Edge>>>,
}

impl Requirements {
    pub fn record(&self, formal: Ty, actual: Ty, subst: &Rc<Substitution>, span: Span) {
        self.uses
            .borrow_mut()
            .entry(formal)
            .or_default()
            .push(Edge {
                actual,
                subst: subst.clone(),
                span,
            });
    }

    pub fn solve(self, module: &mut Module) -> Result<()> {
        // An alias can name a parameter of the conformer. Propagate all
        // the requirements with the interface's arguments specialized.
        for owner in module
            .types
            .values()
            .filter(|d| d.kind != Kind::Interface && !d.associated.is_empty())
        {
            for view in module.interfaces(&owner.ty) {
                let subst = Rc::new(module.member_subst(view, owner.ty));
                for (name, member) in &module.types[module.name(view)].associated {
                    if let Some(alias) = owner.associated.get(name) {
                        self.record(member.ty, alias.ty, &subst, alias.name.span);
                    }
                }
            }
        }
        let uses = self.uses.into_inner();
        let mut pending = module.tcx.constrained_types();
        while let Some(source) = pending.pop() {
            check_conflicts(module, source)?;
            let Some(edges) = uses.get(&source) else {
                continue;
            };
            for edge in edges {
                let actual = edge.actual;
                // Only the declaring interface owns an associated type. A
                // consumer's T.Key projection cannot change T's contract.
                match module.kind(actual) {
                    TyKind::Param(name) if name != "Self" => {}
                    TyKind::Projection(base, name)
                        if module.nominal(base).is_some_and(|o| {
                            o.associated.get(name).is_some_and(|m| m.ty == actual)
                        }) => {}
                    _ => continue,
                }
                for requirement in module.tcx.requirements(source) {
                    let interface = module.tcx.substitute(requirement.interface, &edge.subst);
                    if !module.tcx.bound_in_scope(actual, interface) {
                        return Err(edge.span.error(format!(
                            "inferred bound '{}: {}' depends on a parameter outside its declaration",
                            module.describe(actual), module.describe(interface)
                        )));
                    }
                    if module.tcx.contains(interface, actual) {
                        return Err(edge.span.error("recursively expanding interface bound"));
                    }
                    let inferred = Bound {
                        interface,
                        span: edge.span,
                        source: Some((source, requirement.interface)),
                    };
                    if module.tcx.add_bound(actual, inferred) {
                        pending.push(actual);
                    }
                }
            }
        }
        // Check after reaching a fixed point: a projection may reference a
        // declaration whose associated requirements were inferred later.
        for (formal, edges) in uses {
            for edge in edges {
                check(module, formal, edge.actual, &edge.subst, edge.span)?;
            }
        }
        for owner in module
            .types
            .values_mut()
            .filter(|o| o.kind == Kind::Interface)
        {
            for item in owner.associated.values_mut() {
                item.bounds = module
                    .tcx
                    .requirements(item.ty)
                    .iter()
                    .map(|b| b.interface)
                    .collect();
            }
        }
        Ok(())
    }
}

fn check_conflicts(module: &Module, ty: Ty) -> Result<()> {
    let mut seen = BTreeMap::new();
    let mut associated = BTreeSet::new();
    for interface in module.interfaces(&ty) {
        let name = module.name(interface);
        if let Some(other) = seen.insert(name, interface)
            && other != interface
        {
            let span = module.tcx.requirements(ty).last().unwrap().span;
            return Err(span.error(format!(
                "conflicting specializations of interface '{name}' on '{}': {} and {}",
                module.describe(ty),
                module.describe(other),
                module.describe(interface)
            )));
        }
        for key in module.types[name].associated.keys() {
            if !associated.insert(key) {
                let span = module.tcx.requirements(ty).last().unwrap().span;
                return Err(span.error(format!("ambiguous inherited associated type '{key}'")));
            }
        }
    }
    Ok(())
}

pub(super) fn check(
    module: &Module,
    formal: Ty,
    actual: Ty,
    subst: &Substitution,
    span: Span,
) -> Result<()> {
    for bound in module.tcx.requirements(formal) {
        let expected = module.tcx.substitute(bound.interface, subst);
        if crate::satisfies(module, actual, expected) {
            continue;
        }
        let hint = match module.kind(actual) {
            TyKind::Param(name) => {
                format!(
                    ". Add '{name}: {}' to the generic declaration",
                    module.describe(expected)
                )
            }
            TyKind::Projection(base, name) => module
                .associated(base, name)
                .map(|(parent, _)| {
                    format!(
                        ". Add 'type {name}: {}' to interface '{}'",
                        module.describe(expected),
                        module.name(parent)
                    )
                })
                .unwrap_or_default(),
            _ => String::new(),
        };
        return Err(span.error(format!(
            "type '{}' does not satisfy {} (required by {}){hint}",
            module.describe(actual),
            module.describe(expected),
            module.requirement_path(formal, bound.interface)
        )));
    }
    Ok(())
}

pub(super) fn check_arguments(
    module: &Module,
    params: &[Ty],
    subst: &Substitution,
    span: Span,
) -> Result<()> {
    for &param in params {
        check(module, param, subst[&param], subst, span)?;
    }
    Ok(())
}

//! A signature contributes edges from formal parameters to their arguments.
//! Bodies only check the solved requirements and cannot strengthen a signature.
use std::{cell::RefCell, collections::BTreeMap};

use meta_ir::*;
use meta_syntax::{Result, Span, ast};

#[derive(Default)]
pub(super) struct Requirements {
    uses: RefCell<BTreeMap<Ty, Vec<(Ty, Span)>>>,
}

impl Requirements {
    pub fn record(&self, formal: Ty, actual: Ty, span: Span) {
        self.uses
            .borrow_mut()
            .entry(formal)
            .or_default()
            .push((actual, span));
    }

    pub fn solve(self, module: &Module) -> Result<()> {
        // A conformance binds each associated requirement to the concrete
        // alias, which can in turn be a parameter of the implementing type.
        for owner in module
            .types
            .values()
            .filter(|d| d.kind != Kind::Interface && !d.associated.is_empty())
        {
            for view in module.interfaces(&owner.ty) {
                let parent = &module.types[module.name(view)];
                for (name, member) in &parent.associated {
                    if let Some(alias) = owner.associated.get(name) {
                        self.record(member.ty, alias.ty, alias.name.span);
                    }
                }
            }
        }
        let uses = self.uses.into_inner();
        let mut pending: Vec<_> = uses
            .keys()
            .copied()
            .filter(|&p| module.tcx.requires(p, Capability::MapKey))
            .collect();
        while let Some(source) = pending.pop() {
            let Some(edges) = uses.get(&source) else {
                continue;
            };
            for &(actual, _) in edges {
                // A use of T.Key cannot change the contract of T's interface.
                // Only the declaring interface may constrain Key itself.
                let local = match module.kind(actual) {
                    TyKind::Param(_) => true,
                    TyKind::Projection(base, name) => matches!(module.kind(base),
                        TyKind::Named(n, _) if module.types[n].associated.contains_key(name)),
                    _ => false,
                };
                if local && module.tcx.require(actual, Capability::MapKey, Some(source)) {
                    pending.push(actual);
                }
            }
        }
        // Wait until all edges are solved before checking projections, whose
        // declaring interface can occur later in the module.
        for (formal, edges) in uses {
            for (actual, span) in edges {
                check(module, formal, actual, span)?;
            }
        }
        Ok(())
    }
}

pub(super) fn declare(module: &Module, item: &ast::Item, params: &[Ty]) -> Result<()> {
    for (parameter, capability) in &item.modifiers.requirements {
        let name = &module.symbols[parameter.symbol];
        if &module.symbols[capability.symbol] != "mapKey" {
            return Err(capability.span.error(format!(
                "unknown capability '{}'",
                &module.symbols[capability.symbol]
            )));
        }
        let param = params
            .iter()
            .copied()
            .find(|&p| module.name(p) == name)
            .or_else(|| {
                let ast::ItemKind::Nominal(decl) = &item.kind else {
                    return None;
                };
                if decl.kind != ast::Kind::Interface {
                    return None;
                }
                let owner = &module.types[&module.symbols[item.name.symbol]];
                owner.associated.get(name).map(|a| a.ty)
            })
            .ok_or_else(|| {
                parameter
                    .span
                    .error(format!("unknown type parameter '{name}' in @requires"))
            })?;
        if !module.tcx.require(param, Capability::MapKey, None) {
            return Err(parameter
                .span
                .error(format!("duplicate mapKey requirement for '{name}'")));
        }
    }
    Ok(())
}

pub(super) fn check(module: &Module, formal: Ty, actual: Ty, span: Span) -> Result<()> {
    if module.tcx.requires(formal, Capability::MapKey)
        && !module.supports(actual, Capability::MapKey)
    {
        let hint = match module.kind(actual) {
            TyKind::Param(name) => {
                format!(". Add @requires({name}, mapKey) to the generic declaration")
            }
            TyKind::Projection(base, name) => module
                .associated(base, name)
                .map(|(parent, _)| {
                    format!(
                        ". Add @requires({name}, mapKey) to interface '{}'",
                        module.name(parent)
                    )
                })
                .unwrap_or_default(),
            _ => String::new(),
        };
        return Err(span.error(format!(
            "type '{}' cannot be used as a map key (required by {}){hint}",
            module.describe(actual),
            module.requirement_path(formal, Capability::MapKey)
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
        check(module, param, subst[&param], span)?;
    }
    Ok(())
}

//! Build operator tables after signatures and inheritance have been validated.
use std::collections::BTreeMap;

use meta_ir::*;
use meta_syntax::Result;

use crate::calls::substitute_receiver;

type Table = BTreeMap<Operator, Vec<OperatorBinding>>;

pub fn register(module: &mut Module) -> Result<()> {
    // Read declarations, never partially populated tables. Import order and
    // the lexical ordering of a parent and its children must not matter.
    let tables = module
        .types
        .values()
        .map(|data| table(module, data))
        .collect::<Result<Vec<_>>>()?;
    for (data, table) in module.types.values_mut().zip(tables) {
        data.operators = table;
    }
    Ok(())
}

fn table(module: &Module, data: &Nominal) -> Result<Table> {
    let mut table = Table::new();
    let mut signatures = BTreeMap::new();
    let mut roles = BTreeMap::new();
    let mut sources = vec![data.ty];
    if let Some(base) = &data.base {
        sources.push(module.types[base].ty);
    }
    if !data.interfaces.is_empty() {
        sources.extend(module.interfaces(&data.ty));
    }
    for source in sources {
        let parent = &module.types[module.name(source)];
        for requirement in parent.methods.values() {
            let Some(op) = requirement.meta.operator else {
                continue;
            };
            // A witness or override inherits the operator, but retains its
            // own method identity. A refined interface keeps the parent view.
            let name = &requirement.id.name;
            let (receiver, method) = match module.implementation(
                data,
                requirement,
                &substitute_receiver(module, parent, &source),
            ) {
                Some(implementation) => (data.ty, implementation),
                None => (source, requirement),
            };
            if let Some(previous) = roles.insert(&method.id, op) {
                if previous != op {
                    return Err(method
                        .name
                        .span
                        .error(format!("conflicting operator bindings for '{name}'")));
                }
                continue;
            }
            let owner = &module.types[module.name(receiver)];
            let subst = substitute_receiver(module, owner, &receiver);
            let params = method
                .params
                .iter()
                .map(|p| module.tcx.substitute(p.ty, &subst))
                .collect::<Vec<_>>();
            if let Some(first) = signatures.insert((op, params), name) {
                return Err(data.name.span.error(format!(
                    "duplicate operator '{}' signature on '{first}' and '{name}'",
                    op.spelling()
                )));
            }
            table.entry(op).or_default().push(OperatorBinding {
                receiver,
                method: method.id.clone(),
            });
        }
    }
    Ok(table)
}

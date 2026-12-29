//! Build operator tables after signatures and inheritance have been validated.
use std::collections::BTreeMap;
use std::rc::Rc;

use meta_ir::*;
use meta_syntax::Result;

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
                &module.member_subst(source, data.ty),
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
            let subst = module.member_subst(receiver, data.ty);
            let params = method
                .params
                .iter()
                .map(|p| module.tcx.substitute(p.ty, &subst))
                .collect::<Vec<_>>();
            if let Some(previous) = signatures.insert((op, params), method) {
                let first = &previous.id.name;
                return Err(data.name.span.error(format!(
                    "duplicate operator '{}' signature on '{first}' and '{name}'",
                    op.spelling()
                )));
            }
            table.entry(op).or_default().push(OperatorBinding {
                receiver,
                method: method.id.clone(),
                writable: None,
            });
        }
    }
    // Compare signatures on the declaration, before specializing a call.
    // Equal types at a single instantiation do not make a generic setter safe.
    if let Some(getters) = table.get_mut(&Operator::IndexGet) {
        for entry in getters {
            let get = module.function(&entry.method);
            let subst = module.member_subst(entry.receiver, data.ty);
            let pair = [get.params[0].ty, get.result].map(|t| module.tcx.substitute(t, &subst));
            if let Some(set) = signatures.get(&(Operator::IndexSet, pair.to_vec()))
                && !get.inline
                && !set.inline
            {
                entry.writable = Some(Rc::new(WritableIndex {
                    owner: data.name.text.clone(),
                    get: get.id.clone(),
                    set: set.id.clone(),
                }));
            }
        }
    }
    Ok(table)
}

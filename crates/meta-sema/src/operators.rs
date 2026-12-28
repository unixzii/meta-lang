//! Build operator tables after signatures and inheritance have been validated.
use std::collections::BTreeMap;

use meta_ir::*;
use meta_syntax::Result;

pub fn register(module: &mut Module) -> Result<()> {
    for data in module.types.values_mut() {
        let mut signatures = BTreeMap::new();
        for method in data.methods.values() {
            let Some(op) = method.meta.operator else {
                continue;
            };
            let params = method.params.iter().map(|p| p.ty).collect::<Vec<_>>();
            if let Some(first) = signatures.insert((op, params), &method.id.name) {
                return Err(method.name.span.error(format!(
                    "duplicate operator '{}' signature on '{first}' and '{}'",
                    op.spelling(),
                    method.id.name
                )));
            }
            data.operators.entry(op).or_default().push(OperatorBinding {
                receiver: data.ty,
                method: method.id.clone(),
            });
        }
    }
    Ok(())
}

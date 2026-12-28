//! Swift only supplies #isolation in a statically isolated context. Propagate
//! the need for that context backwards across synchronous call chains. Async
//! functions already inherit their caller, and native signatures are fixed.
use super::*;
use std::rc::Rc;

type Edges = BTreeMap<Rc<FunctionId>, Vec<Rc<FunctionId>>>;

pub(super) fn callers(module: &Module) -> Result<BTreeSet<Rc<FunctionId>>> {
    let mut pending = Vec::new();
    for f in module.functions.values() {
        if let Some(attr) = &f.meta.native
            && option(attr, "isolation") == Some("caller")
        {
            if f.is_async {
                return Err(attr
                    .name
                    .span
                    .error("isolation: caller requires a synchronous binding"));
            }
            pending.push(f.id.clone());
        }
    }
    let mut marked = BTreeSet::new();
    if pending.is_empty() {
        return Ok(marked);
    }
    let mut edges = Edges::new();
    for f in module
        .functions()
        .filter(|f| f.emitted() && !f.is_async && !f.is_init() && !f.overrides)
    {
        dependencies(module, &f.pool, &f.id, &mut edges);
    }
    // A requirement and each witness must agree on the extra parameter.
    for data in module.types.values().filter(|d| !d.interfaces.is_empty()) {
        for parent in module.interfaces(&data.ty) {
            let interface = &module.types[module.name(parent)];
            let subst = interface
                .type_params
                .iter()
                .copied()
                .zip(module.args(parent).iter().copied())
                .collect();
            for requirement in interface.methods.values() {
                if let Some(witness) = module.implementation(data, requirement, &subst)
                    && !witness.is_async
                {
                    edges
                        .entry(witness.id.clone())
                        .or_default()
                        .push(requirement.id.clone());
                    edges
                        .entry(requirement.id.clone())
                        .or_default()
                        .push(witness.id.clone());
                }
            }
        }
    }
    while let Some(id) = pending.pop() {
        if marked.insert(id.clone())
            && let Some(callers) = edges.remove(&id)
        {
            pending.extend(callers);
        }
    }
    Ok(marked)
}

fn dependencies(module: &Module, pool: &ExprPool, caller: &Rc<FunctionId>, edges: &mut Edges) {
    for expr in pool.nodes.as_slice() {
        dependency(module, expr, caller, edges);
    }
}

fn dependency(module: &Module, expr: &Expr, caller: &Rc<FunctionId>, edges: &mut Edges) {
    match &expr.node {
        Node::Call {
            target: Target::Function(id),
            awaited: false,
            ..
        }
        | Node::FunctionRef(id) => {
            edges.entry(id.clone()).or_default().push(caller.clone());
        }
        Node::Closure(c) if matches!(module.kind(expr.ty), TyKind::Function(sig) if !sig.is_async) =>
        {
            dependencies(module, &c.pool, caller, edges);
        }
        Node::Scope(bindings, _) => {
            for (_, value) in bindings {
                dependency(module, value, caller, edges);
            }
        }
        _ => {}
    }
}

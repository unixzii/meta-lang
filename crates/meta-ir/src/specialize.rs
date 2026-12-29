//! Resolve scalar witnesses after inlining. A JS number has no recoverable
//! width, so compute the transitive set of functions needing type evidence.
use crate::*;
use meta_syntax::Result;
use std::collections::BTreeSet;

fn arithmetic(module: &Module, id: &FunctionId) -> bool {
    use Intrinsic::*;
    id.owner.as_ref().is_some_and(|n| {
        matches!(
            module.types[n].meta.intrinsic,
            Some(
                Numeric | SignedNumeric | SignedInteger | UnsignedInteger | Integer | FloatingPoint
            )
        )
    })
}

fn depends(module: &Module, pool: &ExprPool, marked: &BTreeSet<Rc<FunctionId>>) -> bool {
    pool.nodes.as_slice().iter().any(|expr| match &expr.node {
        Node::Closure(c) => depends(module, &c.pool, marked),
        Node::Call {
            target: Target::Function(id),
            receiver,
            types,
            ..
        } => {
            (arithmetic(module, id)
                && receiver.is_some_and(|r| module.nominal(pool.nodes[r].ty).is_none()))
                || (marked.contains(id) && pool.types[*types].iter().any(|t| !concrete(module, *t)))
        }
        Node::Field {
            owner, receiver, ..
        } => {
            module.types[&module.symbols[*owner]].meta.intrinsic == Some(Intrinsic::FloatingPoint)
                && module.nominal(pool.nodes[*receiver].ty).is_none()
        }
        _ => false,
    })
}

fn concrete(module: &Module, ty: Ty) -> bool {
    !matches!(module.kind(ty), TyKind::Param(_) | TyKind::Projection(..))
        && module.args(ty).iter().all(|&t| concrete(module, t))
}

#[derive(Default)]
struct Pass {
    marked: BTreeSet<Rc<FunctionId>>,
    instances: BTreeMap<(Rc<FunctionId>, Vec<Ty>), Rc<FunctionId>>,
    pending: Vec<Function>,
}

pub fn specialize(module: &mut Module, erased: bool) -> Result<()> {
    let mut pass = Pass::default();
    loop {
        let before = pass.marked.len();
        for f in module.functions().filter(|f| f.emitted()) {
            let generic = !f.type_params.is_empty()
                || f.id
                    .owner
                    .as_ref()
                    .is_some_and(|n| !module.types[n].type_params.is_empty());
            if generic && depends(module, &f.pool, &pass.marked) {
                if f.meta.exported || f.is_init() || (!erased && f.id.owner.is_some()) {
                    if erased {
                        return Err(f.name.span.error("generic operation requires concrete type evidence on JavaScript; expose a concrete entry point"));
                    }
                    continue;
                }
                pass.marked.insert(f.id.clone());
            }
        }
        if before == pass.marked.len() {
            break;
        }
    }
    // Preserve a generic implementation when there are open call sites.
    // A concrete call can instead use the original native storage directly.
    for f in module.functions().filter(|f| f.emitted()) {
        if f.id.owner.is_none()
            && !f.meta.exported
            && f.type_params.iter().any(|&t| {
                module.interfaces(&t).iter().any(|&bound| {
                    matches!(
                        module.intrinsic(bound),
                        Some(Intrinsic::Comparable | Intrinsic::Equatable | Intrinsic::Traversable)
                    )
                })
            })
        {
            pass.marked.insert(f.id.clone());
        }
    }
    // Only revisit pools containing a specialization site. Ordinary
    // monomorphic functions need no mutable lookup or second traversal.
    let mut work = Vec::new();
    let mut keep = BTreeSet::new();
    let mut pending = BTreeSet::new();
    for f in module
        .functions()
        .filter(|f| f.emitted() && !pass.marked.contains(&f.id))
    {
        if pass.plan(module, &f.pool, &mut pending) {
            work.push(f.id.clone());
        }
    }
    while let Some(id) = pending.pop_first() {
        if keep.insert(id.clone()) && pass.plan(module, &module.function(&id).pool, &mut pending) {
            work.push(id);
        }
    }
    for id in pass.marked.difference(&keep) {
        module.definition_mut(id).meta.has_body = false;
    }
    for id in work {
        let mut pool = std::mem::take(&mut module.definition_mut(&id).pool);
        pass.pool(module, &mut pool)?;
        module.definition_mut(&id).pool = pool;
    }
    while let Some(mut f) = pass.pending.pop() {
        pass.pool(module, &mut f.pool)?;
        if let Some(owner) = &f.id.owner {
            module.types.get_mut(owner).unwrap().methods.insert(f);
        } else {
            module.functions.insert(f);
        }
    }
    Ok(())
}

impl Module {
    fn definition_mut(&mut self, id: &FunctionId) -> &mut Function {
        if let Some(owner) = &id.owner {
            self.types
                .get_mut(owner)
                .unwrap()
                .methods
                .definition_mut(id)
        } else {
            self.functions.definition_mut(id)
        }
    }
}

impl Pass {
    fn instance(
        &mut self,
        module: &Module,
        id: &Rc<FunctionId>,
        types: &[Ty],
    ) -> Result<Rc<FunctionId>> {
        let key = (id.clone(), types.to_vec());
        if let Some(instance) = self.instances.get(&key) {
            return Ok(instance.clone());
        }
        let mut f = module.function(id).clone();
        if self.instances.len() >= 4096 {
            return Err(f.name.span.error("generic specialization limit exceeded"));
        }
        let owner = id.owner.clone();
        let name = format!("__metaSpecialized_{}_{}", id.name, self.instances.len());
        f.id = Rc::new(FunctionId {
            owner,
            name: name.clone(),
            index: 0,
        });
        f.name.text = name;
        f.meta.has_body = true;
        f.meta.trusted = false;
        self.instances.insert(key, f.id.clone());
        let owner =
            f.id.owner
                .iter()
                .flat_map(|n| module.types[n].type_params.iter().copied());
        let subst = owner
            .chain(f.type_params.drain(..))
            .zip(types.iter().copied())
            .collect();
        f.generics.clear();
        for p in &mut f.params {
            p.ty = module.tcx.substitute(p.ty, &subst);
        }
        f.result = module.tcx.substitute(f.result, &subst);
        substitute_pool(module, &mut f.pool, &subst)?;
        substitute_block(module, &f.pool, &mut f.body, &subst)?;
        let result = f.id.clone();
        self.pending.push(f);
        Ok(result)
    }

    fn plan(&self, module: &Module, pool: &ExprPool, keep: &mut BTreeSet<Rc<FunctionId>>) -> bool {
        let mut rewrite = false;
        for expr in pool.nodes.as_slice() {
            match &expr.node {
                Node::Call {
                    target: Target::Function(id),
                    types,
                    ..
                } => {
                    if !pool.types[*types].is_empty() && self.marked.contains(id) {
                        if pool.types[*types].iter().all(|&t| concrete(module, t)) {
                            rewrite = true;
                        } else {
                            keep.insert(id.clone());
                        }
                    } else if !rewrite
                        && id
                            .owner
                            .as_ref()
                            .is_some_and(|n| module.types[n].kind == Kind::Interface)
                    {
                        rewrite = true;
                    }
                }
                Node::Field { owner, .. } if !rewrite => {
                    rewrite = module.types[&module.symbols[*owner]].kind == Kind::Interface;
                }
                Node::Closure(c) => rewrite |= self.plan(module, &c.pool, keep),
                _ => {}
            }
        }
        rewrite
    }

    fn pool(&mut self, module: &Module, pool: &mut ExprPool) -> Result<()> {
        for i in 0..pool.nodes.as_slice().len() {
            let expr = &pool.nodes.as_slice()[i];
            match &expr.node {
                Node::Closure(_) => {
                    if let Node::Closure(c) = &mut pool.nodes.as_mut_slice()[i].node {
                        self.pool(module, &mut c.pool)?;
                    }
                }
                Node::Field {
                    receiver, owner, ..
                } if module.types[&module.symbols[*owner]].kind == Kind::Interface => {
                    let ty = pool.nodes[*receiver].ty;
                    if let Some(data) = module.nominal(ty)
                        && data.meta.intrinsic.is_some()
                        && let Node::Field { owner, .. } = &mut pool.nodes.as_mut_slice()[i].node
                    {
                        *owner = module.symbols.lookup(&data.name.text).unwrap();
                    }
                }
                Node::Call {
                    target: Target::Function(id),
                    types,
                    receiver,
                    ..
                } => {
                    let args = &pool.types[*types];
                    let new = if self.marked.contains(id)
                        && args.iter().all(|t| concrete(module, *t))
                    {
                        self.instance(module, id, args)?
                    } else if let Some(r) = receiver
                        && let Some(owner) = &id.owner
                        && module.types[owner].kind == Kind::Interface
                        && let Some(data) = module.nominal(pool.nodes[*r].ty)
                        && (data.meta.intrinsic.is_some() || arithmetic(module, id))
                    {
                        let required = module.function(id);
                        let view = module
                            .interfaces(&data.ty)
                            .into_iter()
                            .find(|&v| module.name(v) == owner)
                            .ok_or_else(|| expr.span.error("missing specialized conformance"))?;
                        let subst = module.member_subst(view, data.ty);
                        module
                            .implementation(data, required, &subst)
                            .ok_or_else(|| {
                                expr.span.error("missing specialized operation witness")
                            })?
                            .id
                            .clone()
                    } else {
                        continue;
                    };
                    if let Node::Call { target, types, .. } = &mut pool.nodes.as_mut_slice()[i].node
                    {
                        *target = Target::Function(new);
                        *types = Default::default();
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn substitute_pool(module: &Module, pool: &mut ExprPool, subst: &Substitution) -> Result<()> {
    for ty in pool.types.as_mut_slice() {
        *ty = module.tcx.substitute(*ty, subst);
    }
    for pat in pool.patterns.as_mut_slice() {
        pat.ty = module.tcx.substitute(pat.ty, subst);
    }
    for expr in pool.nodes.as_mut_slice() {
        expr.ty = module.tcx.substitute(expr.ty, subst);
        if let Node::Closure(c) = &mut expr.node {
            substitute_pool(module, &mut c.pool, subst)?;
            substitute_block(module, &c.pool, &mut c.body, subst)?;
        }
    }
    Ok(())
}

fn substitute_block(
    module: &Module,
    pool: &ExprPool,
    block: &mut Block,
    subst: &Substitution,
) -> Result<()> {
    for stmt in block {
        match stmt {
            Stmt::Local { ty, .. } => *ty = module.tcx.substitute(*ty, subst),
            Stmt::ForEach {
                source,
                element,
                plan,
                body,
                ..
            } => {
                *element = module.tcx.substitute(*element, subst);
                if matches!(plan, Iteration::Generic(_)) {
                    let expr = &pool.nodes[*source];
                    *plan = module.traversal(expr.ty, expr.span)?.1;
                }
                substitute_block(module, pool, body, subst)?;
            }
            Stmt::If { yes, no, .. } => {
                substitute_block(module, pool, yes, subst)?;
                substitute_block(module, pool, no, subst)?;
            }
            Stmt::Switch { arms, .. } => {
                for arm in arms {
                    substitute_block(module, pool, &mut arm.body, subst)?;
                }
            }
            Stmt::While(_, body) => substitute_block(module, pool, body, subst)?,
            _ => {}
        }
    }
    Ok(())
}

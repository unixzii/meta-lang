//! Swift-only storage decisions over the specialized, typed program.
//! A fresh list may lose its wrapper only when every use consumes storage.
//! Borrowing an existing wrapper additionally requires a closed call graph
//! that cannot reach the same storage by another path or call back into Meta.
use super::*;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Read,
    Write,
}

type Signature = BTreeMap<usize, Mode>;
pub(super) type Borrows = BTreeMap<Rc<FunctionId>, Signature>;
pub(super) type Arrays = BTreeMap<LocalId, Mode>;

fn list(m: &Module, ty: Ty) -> bool {
    m.intrinsic(ty) == Some(Intrinsic::MutableList)
}

fn parameter(m: &Module, p: &Param) -> LocalId {
    LocalId::User(m.symbols.lookup(&p.name.text).unwrap())
}

fn intrinsic(m: &Module, target: &Target) -> Option<Intrinsic> {
    m.function(target.function()?).meta.intrinsic
}

#[derive(Default)]
struct Safety {
    values: BTreeMap<Ty, bool>,
    functions: BTreeMap<Rc<FunctionId>, Option<Signature>>,
}

impl Safety {
    // Only allow concrete values whose fields cannot hide another list.
    // Cache nested data layouts, which can share many common subtrees.
    fn plain(&mut self, m: &Module, ty: Ty) -> bool {
        match m.kind(ty) {
            TyKind::Unit | TyKind::Bool | TyKind::Text => true,
            TyKind::Optional(t) => self.plain(m, t),
            TyKind::Named(name, _) => {
                if let Some(&ok) = self.values.get(&ty) {
                    return ok;
                }
                self.values.insert(ty, false);
                let d = &m.types[name];
                let ok = d.kind == Kind::Data
                    && d.type_params.is_empty()
                    && if d.meta.host {
                        d.meta.trusted
                    } else {
                        d.fields.iter().all(|f| self.plain(m, f.ty))
                    };
                self.values.insert(ty, ok);
                ok
            }
            _ => ty.numeric(),
        }
    }

    // Follow synchronous, statically resolved helpers. The pessimistic entry
    // cuts recursive cycles. An empty signature denotes a safe scalar helper.
    fn signature(&mut self, m: &Module, f: &Function) -> Option<Signature> {
        if let Some(sig) = self.functions.get(&f.id) {
            return sig.clone();
        }
        self.functions.insert(f.id.clone(), None);
        if !f.emitted()
            || f.is_async
            || f.overrides
            || f.meta.open
            || f.is_init()
            || !f.type_params.is_empty()
            || !self.plain(m, f.result)
            || f.id.owner.as_ref().is_some_and(|n| {
                let d = &m.types[n];
                d.meta.host || d.base.is_some() || !d.type_params.is_empty()
            })
        {
            return None;
        }
        let uses = Uses::analyze(m, f, &Borrows::new());
        if uses.opaque_iteration {
            return None;
        }
        let mut sig = Signature::new();
        let mut lists = BTreeSet::new();
        for (i, p) in f.params.iter().enumerate() {
            if list(m, p.ty) {
                // Distinct concrete element types rule out aliasing between
                // two parameters, even if the caller has multiple aliases.
                if !self.plain(m, m.args(p.ty)[0]) || !lists.insert(p.ty) {
                    return None;
                }
                sig.insert(i, uses.mode(parameter(m, p))?);
            } else if !self.plain(m, p.ty) {
                return None;
            }
        }
        for expr in f.pool.nodes.as_slice() {
            if !matches!(expr.node, Node::This)
                && !self.plain(m, expr.ty)
                && !(list(m, expr.ty) && matches!(expr.node, Node::Local(_)))
            {
                return None;
            }
            let ok = match &expr.node {
                Node::Closure(_) | Node::FunctionRef(_) | Node::Super | Node::WeakRead(_) => false,
                Node::StaticField { owner, .. } => m.types[&m.symbols[*owner]].meta.trusted,
                Node::Call { target, .. } => match target {
                    Target::Index(pair) => {
                        m.function(&pair.get).meta.intrinsic == Some(Intrinsic::ListGet)
                            && m.function(&pair.set).meta.intrinsic == Some(Intrinsic::ListSet)
                    }
                    Target::Function(id) => {
                        let callee = m.function(id);
                        callee.meta.intrinsic.is_some()
                            || (callee.meta.trusted
                                && callee.meta.host
                                && id
                                    .owner
                                    .as_ref()
                                    .is_some_and(|n| m.types[n].kind == Kind::Data))
                            || self.signature(m, callee).is_some()
                    }
                    Target::Construct(_) => m.nominal(expr.ty).is_some_and(|d| {
                        d.kind == Kind::Data
                            && if d.meta.host {
                                d.meta.trusted
                            } else {
                                !d.methods.contains_key(INIT)
                            }
                    }),
                    Target::Convert(_) => true,
                    _ => false,
                },
                // A structural comparison may invoke user-defined equality.
                Node::Binary(Binary::Eq | Binary::Ne, a, _) => !matches!(
                    m.kind(m.tcx.required(f.pool.nodes[*a].ty)),
                    TyKind::Named(..)
                ),
                _ => true,
            };
            if !ok {
                return None;
            }
        }
        self.functions.insert(f.id.clone(), Some(sig.clone()));
        Some(sig)
    }
}

// Keep the original calling convention if the function can be taken as a
// value. At direct sites require stable storage and inert arguments so a
// later argument cannot mutate an earlier snapshot or rebind its source.
fn check_sites(m: &Module, pool: &ExprPool, nodes: &[Expr], borrows: &mut Borrows) {
    for expr in nodes {
        match &expr.node {
            Node::FunctionRef(id) => {
                borrows.remove(id);
            }
            Node::Closure(c) => check_sites(m, &c.pool, c.pool.nodes.as_slice(), borrows),
            Node::Call {
                target: Target::Function(id),
                args,
                ..
            } if borrows.contains_key(id) => {
                let args = &pool.nodes[*args];
                if args.iter().enumerate().any(|(i, arg)| {
                    match borrows[id].get(&i) {
                        Some(Mode::Write) => {
                            return !matches!(
                                arg.node,
                                Node::Local(LocalId::User(_) | LocalId::Temp(_))
                            );
                        }
                        Some(Mode::Read)
                            if !matches!(arg.node, Node::Local(_) | Node::Field { .. }) =>
                        {
                            return true;
                        }
                        _ => {}
                    }
                    pool.any_evaluated(arg, &|node| match node {
                        Node::Call {
                            target: Target::Convert(_),
                            ..
                        } => false,
                        Node::Field { owner, .. } => {
                            let d = &m.types[&m.symbols[*owner]];
                            d.meta.host || d.kind == Kind::Interface
                        }
                        Node::Call {
                            target,
                            receiver: Some(r),
                            ..
                        } if pool.nodes[*r].ty.numeric() && intrinsic(m, target).is_some() => false,
                        Node::Call { .. }
                        | Node::Closure(_)
                        | Node::StaticField { .. }
                        | Node::Binary(Binary::Eq | Binary::Ne, ..) => true,
                        _ => false,
                    })
                }) {
                    borrows.remove(id);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn plan(m: &Module) -> Borrows {
    let mut borrows = Borrows::new();
    let mut safety = Safety::default();
    for f in m.functions().filter(|f| {
        f.emitted()
            && !f.meta.trusted
            && !f.meta.exported
            && f.meta.operator.is_none()
            && !f.variadic
            && f.params.iter().any(|p| list(m, p.ty))
    }) {
        let group = if let Some(n) = &f.id.owner {
            if f.meta.access != Access::Private {
                continue;
            }
            &m.types[n].methods
        } else {
            &m.functions
        };
        if group.overloads(&f.id.name).len() == 1
            && let Some(sig) = safety.signature(m, f)
            && sig.values().any(|&mode| mode == Mode::Write)
        {
            borrows.insert(f.id.clone(), sig);
        }
    }
    if !borrows.is_empty() {
        for f in m.functions().filter(|f| f.emitted()) {
            check_sites(m, &f.pool, f.pool.nodes.as_slice(), &mut borrows);
        }
        for init in m.types.values().flat_map(|d| &d.initializers) {
            check_sites(m, &init.pool, init.pool.nodes.as_slice(), &mut borrows);
            check_sites(m, &init.pool, &init.fields, &mut borrows);
            if let Some((_, args)) = &init.super_call {
                check_sites(m, &init.pool, args, &mut borrows);
            }
        }
    }
    borrows
}

#[derive(Default)]
struct Uses {
    escaped: BTreeSet<LocalId>,
    written: BTreeSet<LocalId>,
    declared: BTreeSet<LocalId>,
    fresh: BTreeSet<LocalId>,
    opaque_iteration: bool,
}

impl Uses {
    fn mode(&self, id: LocalId) -> Option<Mode> {
        if self.escaped.contains(&id) {
            None
        } else if self.written.contains(&id) {
            Some(Mode::Write)
        } else {
            Some(Mode::Read)
        }
    }

    fn observe(&mut self, expr: &Expr, mode: Option<Mode>) {
        if let Node::Local(id) = expr.node {
            match mode {
                None => {
                    self.escaped.insert(id);
                }
                Some(Mode::Write) => {
                    self.written.insert(id);
                }
                Some(Mode::Read) => {}
            }
        }
    }

    fn declare(&mut self, id: LocalId) {
        // Sibling scopes can reuse a symbol. Do not conflate their lifetimes.
        if !self.declared.insert(id) {
            self.escaped.insert(id);
        }
    }

    fn block(&mut self, m: &Module, pool: &ExprPool, body: &Block) {
        for stmt in body {
            match stmt {
                Stmt::Local {
                    name,
                    mutable,
                    ty,
                    value,
                } => {
                    self.declare(*name);
                    let init = &pool.nodes[*value];
                    if !mutable
                        && list(m, *ty)
                        && let Node::Call { target, .. } = &init.node
                        && matches!(
                            intrinsic(m, target),
                            Some(Intrinsic::MutableListNew | Intrinsic::ToMutableList)
                        )
                    {
                        self.fresh.insert(*name);
                    }
                    self.observe(init, None);
                }
                Stmt::Assign { target, value, .. } => {
                    let lhs = &pool.nodes[*target];
                    if let Node::Call {
                        target: Target::Index(pair),
                        receiver: Some(r),
                        ..
                    } = &lhs.node
                        && m.function(&pair.set).meta.intrinsic == Some(Intrinsic::ListSet)
                    {
                        self.observe(&pool.nodes[*r], Some(Mode::Write));
                    }
                    self.observe(lhs, None);
                    self.observe(&pool.nodes[*value], None);
                }
                Stmt::Expr(id) | Stmt::Return(Some(id)) => self.observe(&pool.nodes[*id], None),
                Stmt::ForEach {
                    source,
                    name,
                    plan,
                    body,
                    ..
                } => {
                    self.declare(*name);
                    self.opaque_iteration |= !matches!(plan, Iteration::Intrinsic(_));
                    self.observe(
                        &pool.nodes[*source],
                        matches!(plan, Iteration::Intrinsic(Intrinsic::MutableList))
                            .then_some(Mode::Read),
                    );
                    self.block(m, pool, body);
                }
                Stmt::While(id, body) => {
                    self.observe(&pool.nodes[*id], None);
                    self.block(m, pool, body);
                }
                Stmt::If {
                    condition,
                    binding,
                    yes,
                    no,
                } => {
                    if let Some(name) = binding
                        && let Some(s) = m.symbols.lookup(name)
                    {
                        self.declare(LocalId::User(s));
                    }
                    self.observe(&pool.nodes[*condition], None);
                    self.block(m, pool, yes);
                    self.block(m, pool, no);
                }
                Stmt::Switch { value, arms, .. } => {
                    self.observe(&pool.nodes[*value], None);
                    for arm in arms {
                        if let Some(id) = arm.guard {
                            self.observe(&pool.nodes[id], None);
                        }
                        self.block(m, pool, &arm.body);
                    }
                }
                Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
            }
        }
    }

    fn analyze(m: &Module, f: &Function, borrows: &Borrows) -> Self {
        use Intrinsic::*;
        let pool = &f.pool;
        let mut uses = Self::default();
        for p in &f.params {
            uses.declare(parameter(m, p));
        }
        uses.block(m, pool, &f.body);
        for expr in pool.nodes.as_slice() {
            match &expr.node {
                Node::Call {
                    target,
                    receiver,
                    args,
                    ..
                } => {
                    if let Some(r) = receiver {
                        let mode = match intrinsic(m, target) {
                            Some(ListSize | ListIsEmpty | ListGet | ListGetOrNull | ToList) => {
                                Some(Mode::Read)
                            }
                            Some(ListSet | ListAppend | ListInsert | ListRemoveAt | ListClear) => {
                                Some(Mode::Write)
                            }
                            _ => None,
                        };
                        uses.observe(&pool.nodes[*r], mode);
                    }
                    let sig = target.function().and_then(|id| borrows.get(id));
                    for (i, arg) in pool.nodes[*args].iter().enumerate() {
                        uses.observe(arg, sig.and_then(|s| s.get(&i)).copied());
                    }
                }
                Node::Field {
                    receiver,
                    owner,
                    name,
                } => {
                    let op = m.types[&m.symbols[*owner]]
                        .field(&m.symbols[*name])
                        .and_then(|f| f.meta.intrinsic);
                    uses.observe(
                        &pool.nodes[*receiver],
                        matches!(op, Some(ListSize | ListIsEmpty)).then_some(Mode::Read),
                    );
                }
                Node::Binary(_, a, b) => {
                    uses.observe(&pool.nodes[*a], None);
                    uses.observe(&pool.nodes[*b], None);
                }
                Node::Unary(_, id) | Node::Coerce(id) => uses.observe(&pool.nodes[*id], None),
                Node::Switch(id, arms) => {
                    uses.observe(&pool.nodes[*id], None);
                    for arm in arms {
                        if let Some(id) = arm.guard {
                            uses.observe(&pool.nodes[id], None);
                        }
                        uses.observe(&pool.nodes[arm.body], None);
                    }
                }
                Node::Scope(bindings, body) => {
                    for (name, id) in bindings {
                        uses.declare(*name);
                        uses.observe(&pool.nodes[*id], None);
                    }
                    uses.observe(&pool.nodes[*body], None);
                }
                Node::Closure(_) => {
                    uses.fresh.clear();
                    break;
                }
                Node::WeakRead(id) => {
                    uses.escaped.insert(*id);
                }
                Node::Local(_)
                | Node::This
                | Node::Super
                | Node::StaticField { .. }
                | Node::FunctionRef(_)
                | Node::Bool(_)
                | Node::Int(_)
                | Node::Float(_)
                | Node::Text(_)
                | Node::Null => {}
            }
        }
        uses
    }
}

impl Generator<'_> {
    pub(super) fn arrays_for(&self, f: &Function) -> Arrays {
        let mut arrays = Arrays::new();
        if let Some(sig) = self.borrows.get(&f.id) {
            for (&i, &mode) in sig {
                arrays.insert(parameter(self.module, &f.params[i]), mode);
            }
        }
        if f.pool
            .nodes
            .as_slice()
            .iter()
            .any(|e| list(self.module, e.ty))
        {
            let uses = Uses::analyze(self.module, f, &self.borrows);
            for &id in &uses.fresh {
                if let Some(mode) = uses.mode(id) {
                    arrays.insert(id, mode);
                }
            }
        }
        arrays
    }

    pub(super) fn array(&self, expr: &Expr) -> bool {
        matches!(expr.node, Node::Local(id) if self.arrays.contains_key(&id))
    }

    pub(super) fn array_type(&mut self, ty: Ty) -> String {
        format!("[{}]", self.ty(&self.module.args(ty)[0]))
    }
}

//! Mutable receiver calls and inout arguments share the same storage rules.
//! A class introduces a new reference boundary. Value fields and subscripts
//! require a writable path all the way back to that boundary or a variable.
use super::*;

#[derive(PartialEq)]
enum Root {
    Local(LocalId),
    This,
    Temporary(u32),
}

struct Path {
    root: Root,
    fields: Vec<Symbol>,
    indivisible: bool,
}

impl Path {
    fn new(root: Root) -> Self {
        Self {
            root,
            fields: Vec::new(),
            indivisible: false,
        }
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.root == other.root
            && (self.fields.starts_with(&other.fields) || other.fields.starts_with(&self.fields))
    }
}

impl Checker<'_> {
    pub(crate) fn mutating_call(&self, expr: &Expr) -> bool {
        matches!(&expr.node, Node::Call { target: Target::Function(id), .. } if self.module.function(id).mutating)
    }

    fn path(&self, pool: &ExprPool, expr: &Expr, write: bool) -> Result<Path> {
        let immutable = || {
            expr.span
                .error("cannot modify an immutable value; use a var binding or a mutating method")
        };
        match &expr.node {
            Node::Local(id) => {
                if write
                    && !matches!(
                        id,
                        LocalId::Mutable(_) | LocalId::Inout(_) | LocalId::Iterator(_)
                    )
                {
                    return Err(immutable());
                }
                Ok(Path::new(Root::Local(*id)))
            }
            Node::This | Node::Super => {
                if write && !self.function.is_some_and(|f| f.mutating) {
                    return Err(immutable());
                }
                Ok(Path::new(Root::This))
            }
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let data = &self.module.types[&self.module.symbols[*owner]];
                if write && !data.field(&self.module.symbols[*name]).unwrap().mutable {
                    return Err(immutable());
                }
                let base = &pool.nodes[*receiver];
                let mut path = self.path(pool, base, write && data.kind != Kind::Class)?;
                // Only stored value fields are known to be disjoint. A
                // requirement may use computed accessors with shared state.
                if data.kind == Kind::Interface || data.meta.external {
                    path.indivisible = true;
                }
                if !path.indivisible {
                    path.fields.push(*name);
                }
                // Accessing a value inside a class property borrows that
                // property in its entirety for the duration of the call.
                if data.kind == Kind::Class {
                    path.indivisible = true;
                }
                Ok(path)
            }
            Node::Call {
                target: Target::Index(pair),
                receiver: Some(base),
                ..
            } => {
                let mut path = self.path(
                    pool,
                    &pool.nodes[*base],
                    write && self.module.function(&pair.set).mutating,
                )?;
                // Distinct keys can still refer to the same collection storage.
                path.indivisible = true;
                Ok(path)
            }
            _ if !write => Ok(Path::new(Root::Temporary(expr.span.start))),
            _ => Err(expr
                .span
                .error("expected writable storage (a var, mutable field or writable subscript)")),
        }
    }

    pub(super) fn check_assignment(&self, target: &Expr) -> Result<()> {
        let pool = self.pool.borrow();
        if matches!(target.node, Node::This | Node::Super) {
            return Err(target.span.error("cannot assign to the receiver"));
        }
        self.path(&pool, target, true)?;
        Ok(())
    }

    pub(crate) fn check_accesses(
        &self,
        receiver: Option<&Expr>,
        f: &Function,
        args: &[Expr],
    ) -> Result<()> {
        if !f.mutating && !f.params.iter().any(|p| p.inout) {
            return Ok(());
        }
        let pool = self.pool.borrow();
        for (arg, param) in args.iter().zip(&f.params) {
            if param.inout {
                if matches!(arg.node, Node::This | Node::Super) {
                    return Err(arg
                        .span
                        .error("cannot pass the receiver itself as an inout argument"));
                }
                if matches!(arg.node, Node::Coerce(_)) {
                    return Err(arg
                        .span
                        .error("inout storage must match the parameter type exactly"));
                }
            }
        }
        let mut paths = Vec::new();
        for expr in receiver.into_iter().filter(|_| f.mutating).chain(
            args.iter()
                .zip(&f.params)
                .filter_map(|(arg, param)| param.inout.then_some(arg)),
        ) {
            let path = self.path(&pool, expr, true)?;
            if paths.iter().any(|other| path.overlaps(other)) {
                return Err(expr
                    .span
                    .error("overlapping mutable access in a single call"));
            }
            paths.push(path);
        }
        Ok(())
    }
}

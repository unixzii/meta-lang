mod closures;
mod coverage;
mod overloads;
mod patterns;

use std::collections::{BTreeMap, BTreeSet};

use meta_ir::*;
use meta_syntax::{
    Result, Span,
    ast::{self, ExprKind as E, ItemKind, StmtKind as S},
};

use crate::{assignable, reference, types};

pub fn bodies(module: &mut Module, items: Vec<ast::Declaration>) -> Result<()> {
    // Release each syntax tree as soon as its typed body is complete.
    for item in items.into_iter().filter(|i| !i.modifiers.external) {
        let name = &module.symbols[item.name.symbol];
        match &item.kind {
            ItemKind::Function(decl) => {
                let sig = module.functions.declaration(name, item.name.span);
                let id = sig.id.clone();
                let mut ctx = Checker::new(module, &item.tree, None, Some(sig));
                let body = ctx.function(decl)?;
                let pool = ctx.pool.into_inner();
                let f = module.functions.definition_mut(&id);
                f.body = body;
                f.pool = pool;
            }
            ItemKind::Nominal(decl) => {
                let data = &module.types[name];
                if data.kind == Kind::Interface {
                    continue;
                }
                let mut initializers = Vec::new();
                if data.kind == Kind::Class && !data.methods.contains_key(INIT) {
                    let ctx = Checker::new(module, &item.tree, Some(data), None);
                    initializers.push(ctx.initialization(data, decl, None)?.0);
                }
                let mut methods = Vec::new();
                for method in &decl.methods {
                    let ItemKind::Function(f) = &method.kind else {
                        unreachable!()
                    };
                    let key = if f.initializer {
                        INIT
                    } else {
                        &module.symbols[method.name.symbol]
                    };
                    let sig = data.methods.declaration(key, method.name.span);
                    let mut ctx = Checker::new(module, &item.tree, Some(data), Some(sig));
                    let body = if f.initializer {
                        let (plan, init_offset) =
                            Checker::new(module, &item.tree, Some(data), Some(sig))
                                .initialization(data, decl, Some(f))?;
                        initializers.push(plan);
                        ctx.initializing = true;
                        ctx.block(&item.tree.statements[f.body.unwrap()][init_offset..])?
                    } else {
                        ctx.function(f)?
                    };
                    methods.push((sig.id.clone(), body, ctx.pool.into_inner()));
                }
                let data = module.types.get_mut(name).unwrap();
                data.initializers = initializers;
                for (id, body, pool) in methods {
                    let f = data.methods.definition_mut(&id);
                    f.pool = pool;
                    f.body = body;
                }
            }
            ItemKind::Enum(_) => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct Binding {
    ty: Ty,
    id: LocalId,
    weak: bool,
}

impl Binding {
    fn local(symbol: Symbol, ty: Ty, mutable: bool) -> Self {
        let id = if mutable {
            LocalId::Mutable(symbol)
        } else {
            LocalId::User(symbol)
        };
        Self {
            ty,
            id,
            weak: false,
        }
    }

    fn read(self) -> (Ty, Node) {
        let node = if self.weak {
            Node::WeakRead(self.id)
        } else {
            Node::Local(self.id)
        };
        (self.ty, node)
    }
}

pub(crate) struct Checker<'a> {
    pub pool: std::cell::RefCell<ExprPool>,
    pub tree: &'a ast::Tree,
    pub module: &'a Module,
    pub owner: Option<&'a Nominal>,
    pub generics: &'a [Ty],
    pub locals: BTreeMap<Symbol, Binding>,
    receiver: Option<Symbol>,
    result: Option<Ty>,
    pub in_closure: bool,
    is_async: bool,
    bindings: Vec<Symbol>,
    pub initializing: bool,
    pub(crate) function: Option<&'a Function>,
    loop_depth: usize,
    switch_depth: usize,
}

impl<'a> Checker<'a> {
    fn new(
        module: &'a Module,
        tree: &'a ast::Tree,
        owner: Option<&'a Nominal>,
        function: Option<&'a Function>,
    ) -> Self {
        let mut locals = BTreeMap::new();
        if let Some(f) = function {
            for p in &f.params {
                let symbol = module.symbols.lookup(&p.name.text).unwrap();
                locals.insert(symbol, Binding::local(symbol, p.ty, false));
            }
        }
        let generics = owner
            .map(|t| t.type_params.as_slice())
            .or_else(|| function.map(|f| f.type_params.as_slice()))
            .unwrap_or_default();
        Self {
            pool: Default::default(),
            module,
            tree,
            owner,
            function,
            generics,
            locals,
            receiver: None,
            result: function.map(|f| f.result),
            in_closure: false,
            is_async: function.is_some_and(|f| f.is_async),
            bindings: Vec::new(),
            initializing: false,
            loop_depth: 0,
            switch_depth: 0,
        }
    }

    pub fn alloc(&self, expr: Expr) -> ExprId {
        self.pool.borrow_mut().nodes.alloc(expr)
    }

    fn function(&mut self, decl: &ast::Function) -> Result<Block> {
        let f = self.function.unwrap();
        let body = self.block(&self.tree.statements[decl.body.unwrap()])?;
        if f.result != Ty::UNIT && !returns(&body) {
            return Err(f.name.span.error("not all paths return a value"));
        }
        Ok(body)
    }

    // Each initializer has its own parameters and leading assignments. Keep
    // these expressions separate from the body so hosts can place them on
    // the appropriate side of super initialization.
    fn initialization(
        mut self,
        data: &Nominal,
        decl: &ast::Nominal,
        init: Option<&ast::Function>,
    ) -> Result<(Initialization, usize)> {
        self.initializing = true;
        let mut plan = Initialization::default();
        if let Some(args) = init.and_then(|f| f.super_args.as_ref()) {
            let args = &self.tree.arguments[*args];
            let parent = &self.module.types[data.base.as_ref().unwrap()];
            self.simple(args.iter().map(|a| &a.value))?;
            let (constructor, _, values) =
                self.initializer_call(parent, args, &[], None, data.name.span)?;
            plan.super_call = Some((constructor.id.clone(), values));
        }
        let body = init
            .and_then(|f| f.body.map(|id| &self.tree.statements[id]))
            .unwrap_or_default();
        let mut offset = 0;
        for (syntax, field) in decl.fields.iter().zip(&data.fields) {
            let expr = if let Some(expr) = &syntax.initial {
                expr
            } else {
                let Some(ast::Stmt {
                    kind:
                        S::Assign {
                            target,
                            value,
                            op: None,
                        },
                    ..
                }) = body.get(offset)
                else {
                    return Err(field
                        .name
                        .span
                        .error("field needs an initializer or a leading assignment in init"));
                };
                if !matches!(&self.tree.exprs[*target].kind, E::Member(obj, n) if matches!(self.tree.exprs[*obj].kind, E::This) && self.module.symbols[n.symbol] == field.name.text)
                {
                    return Err(self.tree.exprs[*target].span.error(format!(
                        "expected initialization of 'this.{}' in declaration order",
                        field.name.text
                    )));
                }
                offset += 1;
                value
            };
            self.simple([expr])?;
            plan.fields.push(self.expected(expr, &field.ty)?);
        }
        plan.pool = self.pool.into_inner();
        Ok((plan, offset))
    }

    fn value_constructor(&self, callee: &ast::ExprId) -> bool {
        match self.tree.exprs[*callee].kind {
            E::ImplicitCase(_) => return true,
            E::Member(obj, _) => return self.enum_owner(obj).is_some(),
            _ => {}
        }
        let E::Name(name) = &self.tree.exprs[*callee].kind else {
            return false;
        };
        self.module
            .types
            .get(&self.module.symbols[*name])
            .is_some_and(|ty| ty.kind == Kind::Struct && !ty.meta.external)
    }

    /// Parameter reads, constants and pure record construction can be reordered
    /// around a host initializer. Calls into arbitrary user code cannot.
    fn simple<'s>(&self, items: impl IntoIterator<Item = &'s ast::ExprId>) -> Result<()> {
        let mut pending: Vec<_> = items.into_iter().collect();
        while let Some(id) = pending.pop() {
            let expr = &self.tree.exprs[*id];
            match &expr.kind {
                E::Integer(_) | E::Float(_) | E::Bool(_) | E::String(_) | E::Null | E::Name(_) => {}
                E::Member(obj, _) if self.enum_owner(*obj).is_some() => {}
                E::ImplicitCase(_) => {}
                E::Unary(_, arg) => pending.push(arg),
                E::Call { callee, args, .. } if self.value_constructor(callee) => {
                    pending.extend(self.tree.arguments[*args].iter().map(|a| &a.value));
                }
                _ => {
                    return Err(expr.span.error(
                        "initializers require constants, parameters or value construction",
                    ));
                }
            }
        }
        Ok(())
    }

    fn bind(&mut self, name: &ast::Ident, ty: Ty, mutable: bool) -> Result<()> {
        types::check_name(name, &self.module.symbols)?;
        if self.locals.contains_key(&name.symbol) {
            return Err(name.span.error(format!(
                "duplicate local '{}'",
                &self.module.symbols[name.symbol]
            )));
        }
        self.bindings.push(name.symbol);
        self.locals
            .insert(name.symbol, Binding::local(name.symbol, ty, mutable));
        Ok(())
    }

    fn scoped(&mut self, body: &[ast::Stmt], local: Option<(&ast::Ident, Ty)>) -> Result<Block> {
        let saved = self.bindings.len();
        if let Some((name, ty)) = local {
            self.bind(name, ty, false)?;
        }
        let result = self.block(body);
        for name in self.bindings.drain(saved..) {
            self.locals.remove(&name);
        }
        result
    }

    fn block(&mut self, body: &[ast::Stmt]) -> Result<Block> {
        let mut result = Vec::with_capacity(body.len());
        let mut terminated = false;
        for stmt in body {
            let span = stmt.span;
            if terminated {
                return Err(span.error("unreachable statement"));
            }
            let checked = match &stmt.kind {
                S::Local {
                    name,
                    mutable,
                    ty,
                    value,
                } => {
                    let value = if let Some(annotation) = ty {
                        let ty = types::value_type(
                            self.module,
                            self.generics,
                            &self.tree.types[*annotation],
                        )?;
                        self.expected(value, &ty)?
                    } else {
                        self.expr(value, None)?
                    };
                    if value.ty == Ty::UNIT {
                        return Err(span.error("a local cannot hold Unit"));
                    }
                    self.bind(name, value.ty, *mutable)?;
                    Stmt::Local {
                        name: self.locals[&name.symbol].id,
                        mutable: *mutable,
                        ty: value.ty,
                        value: self.alloc(value),
                    }
                }
                S::Assign { target, op, value } => self.assignment(target, *op, value)?,
                S::Expr(expr) => {
                    let value = self.expr(expr, None)?;
                    if !matches!(value.node, Node::Call { .. }) {
                        return Err(span.error("expected a call or assignment"));
                    }
                    Stmt::Expr(self.alloc(value))
                }
                S::Return(value) => self.return_statement(*value, span)?,
                S::If {
                    binding,
                    condition,
                    yes,
                    no,
                } => {
                    let condition = if binding.is_some() {
                        self.expr(condition, None)?
                    } else {
                        self.expected(condition, &Ty::BOOL)?
                    };
                    let local = if let Some(name) = binding {
                        let TyKind::Optional(inner) = self.module.kind(condition.ty) else {
                            return Err(condition.span.error("if let requires a nullable value"));
                        };
                        Some((name, inner))
                    } else {
                        None
                    };
                    // Optional binding shadows the nullable name only in the yes branch.
                    let (binding, yes) = if let Some((name, ty)) = local {
                        types::check_name(name, &self.module.symbols)?;
                        let mut binding = Binding::local(name.symbol, ty, false);
                        if self.locals.contains_key(&name.symbol) {
                            binding.id = LocalId::Capture(name.span.start);
                        }
                        let old = self.locals.insert(name.symbol, binding);
                        let body = self.scoped(&self.tree.statements[*yes], None)?;
                        if let Some(old) = old {
                            self.locals.insert(name.symbol, old);
                        } else {
                            self.locals.remove(&name.symbol);
                        }
                        (Some(binding.id.name(self.module).into_owned()), body)
                    } else {
                        (None, self.scoped(&self.tree.statements[*yes], None)?)
                    };
                    Stmt::If {
                        binding,
                        condition: self.alloc(condition),
                        yes,
                        no: self.scoped(&self.tree.statements[*no], None)?,
                    }
                }
                S::While(condition, body) => {
                    let condition = self.expected(condition, &Ty::BOOL)?;
                    self.loop_depth += 1;
                    let body = self.scoped(&self.tree.statements[*body], None)?;
                    self.loop_depth -= 1;
                    Stmt::While(self.alloc(condition), body)
                }
                S::For(name, collection, body) => {
                    let collection = self.expr(collection, None)?;
                    // Iteration is a structural convention available to any type.
                    let iterator = self.implicit_method(collection, "iterator", &[], span)?;
                    let temp = LocalId::Iterator(span.start);
                    let local = Expr {
                        span,
                        ty: iterator.ty,
                        node: Node::Local(temp),
                    };
                    let condition = self.implicit_method(local.clone(), "hasNext", &[], span)?;
                    if condition.ty != Ty::BOOL {
                        return Err(span.error("hasNext must return Bool"));
                    }
                    let next = self.implicit_method(local, "next", &[], span)?;
                    if next.ty == Ty::UNIT {
                        return Err(span.error("next must return a value"));
                    }
                    result.push(Stmt::Local {
                        name: temp,
                        mutable: false,
                        ty: iterator.ty,
                        value: self.alloc(iterator),
                    });
                    self.loop_depth += 1;
                    let mut body =
                        self.scoped(&self.tree.statements[*body], Some((name, next.ty)))?;
                    self.loop_depth -= 1;
                    body.insert(
                        0,
                        Stmt::Local {
                            name: LocalId::User(name.symbol),
                            mutable: false,
                            ty: next.ty,
                            value: self.alloc(next),
                        },
                    );
                    Stmt::While(self.alloc(condition), body)
                }
                S::Switch(value, arms) => self.switch(value, arms, false)?,
                S::IfCase(value, arms) => self.switch(value, arms, true)?,
                S::Break if self.loop_depth > 0 && self.switch_depth == 0 => Stmt::Break,
                S::Continue if self.loop_depth > 0 => Stmt::Continue,
                _ => return Err(span.error("invalid loop control statement")),
            };
            terminated = matches!(checked, Stmt::Break | Stmt::Continue)
                || returns(std::slice::from_ref(&checked));
            result.push(checked);
        }
        Ok(result)
    }

    fn return_statement(&mut self, value: Option<ast::ExprId>, span: Span) -> Result<Stmt> {
        // An unannotated closure learns its result from the first return.
        match (value, self.result) {
            (None, None | Some(Ty::UNIT)) => {
                self.result = Some(Ty::UNIT);
                Ok(Stmt::Return(None))
            }
            (None, Some(expected)) | (Some(_), Some(expected @ Ty::UNIT)) => Err(span.error(
                format!("expected return type {}", self.module.describe(expected)),
            )),
            (Some(id), expected) => {
                let value = if let Some(ty) = expected {
                    self.expected(&id, &ty)?
                } else {
                    self.expr(&id, None)?
                };
                if value.ty == Ty::UNIT {
                    return Err(span.error("use a bare return for Unit"));
                }
                self.result = Some(value.ty);
                Ok(Stmt::Return(Some(self.alloc(value))))
            }
        }
    }

    fn assignment(
        &self,
        target: &ast::ExprId,
        op: Option<Binary>,
        value: &ast::ExprId,
    ) -> Result<Stmt> {
        if let E::Index(obj, idx) = &self.tree.exprs[*target].kind {
            if op.is_some() {
                return Err(self.tree.exprs[*target]
                    .span
                    .error("compound subscript assignment is unsupported"));
            }
            let receiver = self.expr(obj, None)?;
            let call = self.operator_call(
                receiver,
                Operator::IndexSet,
                &[*idx, *value],
                self.tree.exprs[*target].span,
            )?;
            return Ok(Stmt::Expr(self.alloc(call)));
        }
        let target = self.expr(target, None)?;
        let mutable = match &target.node {
            Node::Local(LocalId::Mutable(_)) => true,
            Node::Field {
                owner,
                name,
                receiver,
            } => {
                if op.is_some()
                    && !matches!(
                        self.pool.borrow().nodes[*receiver].node,
                        Node::This | Node::Local(_)
                    )
                {
                    return Err(target
                        .span
                        .error("compound assignment requires a stable receiver"));
                }
                self.module.types[&self.module.symbols[*owner]]
                    .field(&self.module.symbols[*name])
                    .unwrap()
                    .mutable
            }
            _ => false,
        };
        if !mutable {
            return Err(target.span.error("cannot assign to an immutable value"));
        }
        let value = self.expected(value, &target.ty)?;
        let value = if let Some(op) = op {
            self.binary(op, target.clone(), value, target.span)?
        } else {
            value
        };
        Ok(Stmt::Assign {
            target: self.alloc(target),
            value: self.alloc(value),
        })
    }

    pub fn expected(&self, expr: &ast::ExprId, expected: &Ty) -> Result<Expr> {
        let actual = self.expr(expr, Some(expected))?;
        self.coerce(actual, expected)
    }

    pub fn bound<'t>(&'t self, ty: &'t Ty) -> &'t Ty {
        if let TyKind::Param(name) = self.module.kind(*ty)
            && let Some(bound) = self.function.and_then(|f| f.bounds.get(name))
        {
            return bound;
        }
        ty
    }

    pub fn coerce(&self, actual: Expr, expected: &Ty) -> Result<Expr> {
        if &actual.ty == expected {
            return Ok(actual);
        }
        if assignable(&actual.ty, expected, self.module)
            || assignable(self.bound(&actual.ty), expected, self.module)
        {
            return Ok(Expr {
                span: actual.span,
                ty: *expected,
                node: Node::Coerce(self.alloc(actual)),
            });
        }
        Err(actual.span.error(format!(
            "expected {}, found {}",
            self.module.describe(*expected),
            self.module.describe(actual.ty)
        )))
    }

    pub fn expr(&self, expr: &ast::ExprId, hint: Option<&Ty>) -> Result<Expr> {
        let expr = &self.tree.exprs[*expr];
        let span = expr.span;
        let (ty, node) = match &expr.kind {
            E::Switch(value, arms) => return self.switch_expr(*value, arms, span, hint),
            E::Closure(id) => {
                let hint = hint.map(|ty| self.module.tcx.required(*ty));
                let signature = match hint.map(|ty| self.module.kind(ty)) {
                    Some(TyKind::Function(sig)) => Some(sig),
                    Some(_) => return Err(span.error("expected a function type for closure")),
                    None => None,
                };
                return self.closure(
                    &self.tree.closures[*id],
                    span,
                    signature.as_ref().map(Signature::params),
                    signature.as_ref().map(Signature::result),
                    signature.as_ref().is_some_and(|s| s.is_async),
                );
            }
            E::Name(name) => {
                if let Some(local) = self.locals.get(name) {
                    local.read()
                } else {
                    let text = &self.module.symbols[*name];
                    let f = match self.module.functions.overloads(text) {
                        [] => return Err(span.error(format!("unknown value '{text}'"))),
                        [only] => only,
                        group => {
                            let Some(TyKind::Function(sig)) =
                                hint.map(|t| self.module.kind(self.module.tcx.required(*t)))
                            else {
                                return Err(span.error(format!("overloaded reference '{text}' requires an expected function type")));
                            };
                            group
                                .iter()
                                .find(|f| {
                                    f.generics.is_empty()
                                        && f.is_async == sig.is_async
                                        && f.result == sig.result()
                                        && f.params
                                            .iter()
                                            .map(|p| p.ty)
                                            .eq(sig.params().iter().copied())
                                })
                                .ok_or_else(|| {
                                    span.error(format!(
                                        "no matching overload for reference '{text}'"
                                    ))
                                })?
                        }
                    };
                    if !f.generics.is_empty() || f.variadic || (f.inline && !f.meta.exported) {
                        return Err(
                            span.error("function reference requires a concrete emitted signature")
                        );
                    }
                    let inputs = f.params.iter().map(|p| p.ty).collect::<Vec<_>>();
                    (
                        self.module.tcx.function(&inputs, f.result, f.is_async),
                        Node::FunctionRef(f.id.clone()),
                    )
                }
            }
            E::This if self.initializing => {
                return Err(span.error("cannot publish this during initialization"));
            }
            E::This => {
                if let Some(symbol) = self.receiver {
                    self.locals[&symbol].read()
                } else {
                    let data = self.owner.ok_or_else(|| span.error("missing receiver"))?;
                    (data.ty, Node::This)
                }
            }
            E::Super => return Err(span.error("super requires a direct method call")),
            E::Null => {
                let Some(ty) =
                    hint.filter(|t| matches!(self.module.kind(**t), TyKind::Optional(_)))
                else {
                    return Err(span.error("null requires a nullable type"));
                };
                (*ty, Node::Null)
            }
            E::Integer(n) | E::Float(n) => {
                let expected = hint.map(|t| self.module.tcx.required(*t));
                match expected {
                    Some(Ty::F32) => {
                        let value = *n as f32;
                        if !value.is_finite() {
                            return Err(span.error("floating-point literal outside Float32 range"));
                        }
                        (Ty::F32, Node::Float(f64::from(value)))
                    }
                    _ if expected == Some(Ty::F64) || matches!(expr.kind, E::Float(_)) => {
                        if !n.is_finite() {
                            return Err(span.error("floating-point literal must be finite"));
                        }
                        (Ty::F64, Node::Float(*n))
                    }
                    Some(Ty::U8) => {
                        if *n > u8::MAX as f64 {
                            return Err(span.error("integer literal outside UInt8 range"));
                        }
                        (Ty::U8, Node::Int(*n as i32))
                    }
                    _ => {
                        if *n > i32::MAX as f64 {
                            return Err(span.error("integer literal outside Int32 range"));
                        }
                        (Ty::I32, Node::Int(*n as i32))
                    }
                }
            }
            E::String(s) => (Ty::TEXT, Node::Text(self.tree.strings[*s].clone())),
            E::Bool(b) => (Ty::BOOL, Node::Bool(*b)),
            E::Unary(Unary::Negate, rhs)
                if matches!(self.tree.exprs[*rhs].kind, E::Integer(2147483648.0))
                    && !hint.is_some_and(|t| self.module.tcx.required(*t).floating()) =>
            {
                (Ty::I32, Node::Int(i32::MIN))
            }
            E::Unary(op, inner) => {
                let inner = self.expr(inner, hint)?;
                if *op == Unary::Negate && self.has_operator(inner.ty, Operator::Negate) {
                    return self.operator_call(inner, Operator::Negate, &[], span);
                }
                if !matches!(
                    (op, inner.ty),
                    (Unary::Negate, Ty::F64 | Ty::F32 | Ty::I32) | (Unary::Not, Ty::BOOL)
                ) {
                    return Err(span.error("invalid unary operand"));
                }
                (inner.ty, Node::Unary(*op, self.alloc(inner)))
            }
            E::Binary(op, lhs, rhs) => {
                let numeric_hint = hint.filter(|t| {
                    self.module.tcx.required(**t).numeric()
                        && matches!(
                            op,
                            Binary::Add | Binary::Sub | Binary::Mul | Binary::Div | Binary::Rem
                        )
                });
                let contextual = |id: ast::ExprId| match self.tree.exprs[id].kind {
                    E::ImplicitCase(_) => true,
                    E::Call { callee, .. } => {
                        matches!(self.tree.exprs[callee].kind, E::ImplicitCase(_))
                    }
                    _ => false,
                };
                let (a, b) = if matches!(self.tree.exprs[*lhs].kind, E::Null)
                    || (matches!(op, Binary::Eq | Binary::Ne) && contextual(*lhs))
                {
                    let b = self.expr(rhs, None)?;
                    (self.expr(lhs, Some(&b.ty))?, b)
                } else if matches!(self.tree.exprs[*lhs].kind, E::Integer(_))
                    && !matches!(self.tree.exprs[*rhs].kind, E::Null)
                {
                    let b = self.expr(rhs, numeric_hint)?;
                    (self.expr(lhs, Some(&b.ty))?, b)
                } else {
                    let a = self.expr(lhs, numeric_hint)?;
                    if let Some(operator) = Operator::arithmetic(*op)
                        && self.has_operator(a.ty, operator)
                    {
                        return self.operator_call(a, operator, &[*rhs], span);
                    }
                    let b = self.expr(
                        rhs,
                        Some(&if *op == Binary::Coalesce {
                            self.module.tcx.required(a.ty)
                        } else {
                            a.ty
                        }),
                    )?;
                    let a = self.match_numeric_literal(*lhs, a, b.ty)?;
                    (a, b)
                };
                return self.binary(*op, a, b, span);
            }
            E::Call { .. } => return self.call_expression(expr, hint, false),
            E::Await(id) => {
                if !self.is_async {
                    return Err(span.error("await requires an async function or closure"));
                }
                return self.call_expression(&self.tree.exprs[*id], hint, true);
            }
            E::Member(obj, member) => return self.member(obj, member, span, hint),
            E::ImplicitCase(name) => return self.enum_case(None, name, None, span, hint),
            E::Specialized(..) => {
                return Err(span.error("expected an enum case after type arguments"));
            }
            E::Index(obj, index) => {
                let receiver = self.expr(obj, None)?;
                return self.operator_call(receiver, Operator::IndexGet, &[*index], span);
            }
        };
        Ok(Expr { span, ty, node })
    }

    // A decimal literal on the left of a Float32 operand must round before
    // the operation, even if there is no result context (e.g. 0.1 < x).
    pub(crate) fn match_numeric_literal(
        &self,
        id: ast::ExprId,
        value: Expr,
        ty: Ty,
    ) -> Result<Expr> {
        if value.ty != ty && matches!(ty, Ty::F32 | Ty::U8) && self.literal_fits(id, ty) {
            self.expr(&id, Some(&ty))
        } else {
            Ok(value)
        }
    }

    fn comparable(&self, ty: &Ty) -> bool {
        match self.module.kind(*ty) {
            TyKind::Bool | TyKind::Text => true,
            _ if ty.numeric() => true,
            TyKind::Named(n, args) => {
                let data = &self.module.types[n];
                match data.kind {
                    Kind::Enum => (0..data.cases.len()).all(|i| {
                        self.module
                            .payload_types(*ty, i)
                            .iter()
                            .all(|field| self.comparable(field))
                    }),
                    Kind::Struct => {
                        args.is_empty()
                            && (!data.meta.external || !data.fields.is_empty())
                            && data.fields.iter().all(|f| self.comparable(&f.ty))
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    fn binary(&self, op: Binary, a: Expr, b: Expr, span: Span) -> Result<Expr> {
        use Binary::*;
        let ty = match op {
            Coalesce
                if matches!(self.module.kind(a.ty), TyKind::Optional(_))
                    && self.module.tcx.required(a.ty) == b.ty =>
            {
                b.ty
            }
            Eq | Ne
                if a.ty == b.ty
                    && (self.comparable(&a.ty)
                        || matches!(a.node, Node::Null)
                        || matches!(b.node, Node::Null)) =>
            {
                Ty::BOOL
            }
            And | Or if a.ty == Ty::BOOL && b.ty == Ty::BOOL => Ty::BOOL,
            Lt | Le | Gt | Ge if a.ty == b.ty && (a.ty.numeric() || a.ty == Ty::TEXT) => Ty::BOOL,
            Add if a.ty == Ty::TEXT && b.ty == Ty::TEXT => Ty::TEXT,
            Add | Sub | Mul | Div if a.ty.numeric() && a.ty == b.ty => a.ty,
            Rem if a.ty.integer() && b.ty == a.ty => a.ty,
            _ => {
                let tip = if reference(&a.ty, self.module) {
                    ", use sameIdentity for references"
                } else {
                    ""
                };
                return Err(span.error(format!(
                    "invalid operands {} and {}{tip}",
                    self.module.describe(a.ty),
                    self.module.describe(b.ty)
                )));
            }
        };
        Ok(Expr {
            span,
            ty,
            node: Node::Binary(op, self.alloc(a), self.alloc(b)),
        })
    }

    pub fn access(&self, owner: &Nominal, meta: &Metadata, span: Span) -> Result<()> {
        if self
            .function
            .is_some_and(|f| f.inline && f.meta.access != Access::Private)
            && meta.access != Access::Public
        {
            return Err(span.error("inline expansion would expose a non-public member"));
        }
        if meta.access == Access::Public
            || self.owner.is_some_and(|t| {
                t.name.text == owner.name.text
                    || (meta.access == Access::Protected
                        && t.base.as_ref() == Some(&owner.name.text))
            })
        {
            Ok(())
        } else {
            Err(span.error("member is not accessible here"))
        }
    }
}

fn returns(block: &[Stmt]) -> bool {
    match block.last() {
        Some(Stmt::Return(_)) => true,
        Some(Stmt::If { yes, no, .. }) => returns(yes) && returns(no),
        Some(Stmt::Switch { arms, .. }) => arms.iter().all(|arm| returns(&arm.body)),
        _ => false,
    }
}

mod closures;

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
                let mut ctx = Checker::new(module, &item.tree, None, Some(&module.functions[name]));
                let body = ctx.function(decl)?;
                let pool = ctx.pool.into_inner();
                let f = module.functions.get_mut(name).unwrap();
                f.body = body;
                f.pool = pool;
            }
            ItemKind::Nominal(decl) => {
                let data = &module.types[name];
                if data.kind == Kind::Interface {
                    continue;
                }
                let mut initializers = ExprPool::default();
                let mut fields = Vec::new();
                let mut super_args = None;
                let mut init_offset = 0;
                if data.kind == Kind::Class {
                    let mut ctx = Checker::new(module, &item.tree, Some(data), data.constructor());
                    ctx.initializing = true;
                    let init = decl.methods.iter().find_map(|item| match &item.kind {
                        ItemKind::Function(f) if f.initializer => Some(f),
                        _ => None,
                    });
                    if let Some(args) = init.and_then(|f| f.super_args.as_ref()) {
                        let args = &item.tree.arguments[*args];
                        let parent = &module.types[data.base.as_ref().unwrap()];
                        let constructor = parent.constructor().unwrap();
                        ctx.simple(args.iter().map(|a| &a.value))?;
                        super_args = Some(ctx.arguments(
                            args,
                            &constructor.params,
                            &Substitution::new(),
                            item.name.span,
                        )?);
                    }
                    let body = init
                        .and_then(|f| f.body.map(|id| &item.tree.statements[id]))
                        .unwrap_or_default();
                    // Move initializations into the IR's field list. Backends can then
                    // satisfy either Swift's pre-super or JavaScript's post-super rule.
                    for (syntax, field) in decl.fields.iter().zip(&data.fields) {
                        let expr = match &syntax.initial {
                            Some(expr) => expr,
                            None => {
                                let Some(ast::Stmt {
                                    kind:
                                        S::Assign {
                                            target,
                                            value,
                                            op: None,
                                        },
                                    ..
                                }) = body.get(init_offset)
                                else {
                                    return Err(field.name.span.error("field needs an initializer or a leading assignment in init"));
                                };
                                if !matches!(&item.tree.exprs[*target].kind, E::Member(obj, n) if matches!(item.tree.exprs[*obj].kind, E::This) && module.symbols[n.symbol] == field.name.text)
                                {
                                    return Err(item.tree.exprs[*target].span.error(format!(
                                        "expected initialization of 'this.{}' in declaration order",
                                        field.name.text
                                    )));
                                }
                                init_offset += 1;
                                value
                            }
                        };
                        ctx.simple([expr])?;
                        fields.push(ctx.expected(expr, &field.ty)?);
                    }
                    initializers = ctx.pool.into_inner();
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
                    let sig = &data.methods[key];
                    let mut ctx = Checker::new(module, &item.tree, Some(data), Some(sig));
                    let body = if f.initializer {
                        ctx.initializing = true;
                        ctx.block(&item.tree.statements[f.body.unwrap()][init_offset..])?
                    } else {
                        ctx.function(f)?
                    };
                    methods.push((key, body, ctx.pool.into_inner()));
                }
                let data = module.types.get_mut(name).unwrap();
                data.initializers = initializers;
                for (field, initial) in data.fields.iter_mut().zip(fields) {
                    field.initial = Some(initial);
                }
                for (key, body, pool) in methods {
                    let f = data.methods.get_mut(key).unwrap();
                    f.pool = pool;
                    f.body = body;
                    if f.is_init() {
                        f.super_args = super_args.take();
                    }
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
                S::Switch(value, arms) => self.switch(value, arms)?,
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

    fn switch(&mut self, value: &ast::ExprId, arms: &[ast::Arm]) -> Result<Stmt> {
        let value = self.expr(value, None)?;
        let mut pending: BTreeSet<String> = match self.module.kind(value.ty) {
            TyKind::Named(n, _) if self.module.types[n].kind == Kind::Enum => self.module.types[n]
                .cases
                .iter()
                .map(|c| c.name.text.clone())
                .collect(),
            _ => return Err(value.span.error("switch requires an enum")),
        };
        let mut checked = Vec::new();
        self.switch_depth += 1;
        for arm in arms {
            if pending.is_empty() {
                return Err(arm.span.error("unreachable case"));
            }
            let pattern = arm
                .pattern
                .as_ref()
                .map(|n| self.module.symbols[n.symbol].to_owned());
            if let Some(case) = &pattern {
                if !pending.remove(case) {
                    return Err(arm.span.error("duplicate or unknown case"));
                }
            } else {
                pending.clear();
            }
            let local = if let (Some(name), Some(case)) = (&arm.binding, &pattern) {
                let data = &self.module.types[self.module.name(value.ty)];
                let index = data
                    .cases
                    .iter()
                    .position(|c| c.name.text == *case)
                    .unwrap();
                let types = self.module.payload_types(value.ty, index);
                let [ty] = types.as_slice() else {
                    return Err(name.span.error("expected one associated value"));
                };
                Some((name, *ty))
            } else {
                None
            };
            checked.push(Arm {
                pattern,
                binding: arm
                    .binding
                    .as_ref()
                    .map(|n| self.module.symbols[n.symbol].to_owned()),
                body: self.scoped(&self.tree.statements[arm.body], local)?,
            });
        }
        self.switch_depth -= 1;
        if !pending.is_empty() {
            return Err(value.span.error(format!(
                "non-exhaustive switch, missing {}",
                pending.into_iter().collect::<Vec<_>>().join(", ")
            )));
        }
        Ok(Stmt::Switch(self.alloc(value), checked))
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
            let args = [
                ast::Argument {
                    label: None,
                    value: *idx,
                },
                ast::Argument {
                    label: None,
                    value: *value,
                },
            ];
            return Ok(Stmt::Expr(self.alloc(self.implicit_method(
                receiver,
                "set",
                &args,
                self.tree.exprs[*target].span,
            )?)));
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
                    let Some(f) = self.module.functions.get(text) else {
                        return Err(span.error(format!("unknown value '{text}'")));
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
            E::Integer(n) if hint.map(|t| self.module.tcx.required(*t)) != Some(Ty::F64) => {
                // Every Int32 is exactly representable as a double.
                if *n > i32::MAX as f64 {
                    return Err(span.error("integer literal outside Int32 range"));
                }
                (Ty::I32, Node::Int(*n as i32))
            }
            E::Integer(n) | E::Float(n) => {
                let value = *n;
                if !value.is_finite() {
                    return Err(span.error("floating-point literal must be finite"));
                }
                (Ty::F64, Node::Float(value))
            }
            E::String(s) => (Ty::TEXT, Node::Text(self.tree.strings[*s].clone())),
            E::Bool(b) => (Ty::BOOL, Node::Bool(*b)),
            E::Unary(Unary::Negate, rhs)
                if matches!(self.tree.exprs[*rhs].kind, E::Integer(2147483648.0))
                    && hint.map(|t| self.module.tcx.required(*t)) != Some(Ty::F64) =>
            {
                (Ty::I32, Node::Int(i32::MIN))
            }
            E::Unary(op, inner) => {
                let inner = self.expr(inner, hint)?;
                if !matches!(
                    (op, inner.ty),
                    (Unary::Negate, Ty::F64 | Ty::I32) | (Unary::Not, Ty::BOOL)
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
                let (a, b) = if matches!(self.tree.exprs[*lhs].kind, E::Null) {
                    let b = self.expr(rhs, None)?;
                    (self.expr(lhs, Some(&b.ty))?, b)
                } else if matches!(self.tree.exprs[*lhs].kind, E::Integer(_))
                    && !matches!(self.tree.exprs[*rhs].kind, E::Null)
                {
                    let b = self.expr(rhs, numeric_hint)?;
                    (self.expr(lhs, Some(&b.ty))?, b)
                } else {
                    let a = self.expr(lhs, numeric_hint)?;
                    let b = self.expr(
                        rhs,
                        Some(&if *op == Binary::Coalesce {
                            self.module.tcx.required(a.ty)
                        } else {
                            a.ty
                        }),
                    )?;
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
                let arg = ast::Argument {
                    label: None,
                    value: *index,
                };
                return self.implicit_method(receiver, "get", &[arg], span);
            }
        };
        Ok(Expr { span, ty, node })
    }

    fn comparable(&self, ty: &Ty) -> bool {
        match self.module.kind(*ty) {
            TyKind::Bool | TyKind::I32 | TyKind::F64 | TyKind::Text => true,
            TyKind::Named(n, args) if args.is_empty() => {
                let data = &self.module.types[n];
                (data.kind == Kind::Enum && !data.has_payload())
                    || (data.kind == Kind::Struct
                        && (!data.meta.external || !data.fields.is_empty())
                        && data.fields.iter().all(|f| self.comparable(&f.ty)))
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
            Rem if a.ty == Ty::I32 && b.ty == Ty::I32 => Ty::I32,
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
        Some(Stmt::Switch(_, arms)) => arms.iter().all(|arm| returns(&arm.body)),
        _ => false,
    }
}

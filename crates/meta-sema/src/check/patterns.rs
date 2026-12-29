//! Resolve patterns against the subject type before checking each arm.
use super::*;
use meta_syntax::Id;

impl Checker<'_> {
    fn pattern(
        &mut self,
        id: Id<ast::Pattern>,
        ty: Ty,
        scope: &mut BTreeMap<Symbol, Option<Binding>>,
    ) -> Result<Pattern> {
        use ast::PatternKind as P;
        let pat = &self.tree.patterns[id];
        if let TyKind::Optional(inner) = self.module.kind(ty)
            && !matches!(pat.kind, P::Any | P::Bind(_) | P::Null)
        {
            let child = self.pattern(id, inner, scope)?;
            let fields = self.pool.borrow_mut().patterns.list([child]);
            return Ok(Pattern {
                ty,
                kind: PatternKind::Test(Test::Present, fields),
            });
        }
        let literal = |test| PatternKind::Test(test, Default::default());
        let kind = match &pat.kind {
            P::Bool(b) if ty == Ty::BOOL => literal(Test::Bool(*b)),
            P::Int(n) if ty.integer() => {
                if !ty.fits(*n) {
                    return Err(pat.span.error(format!(
                        "integer pattern outside {} range",
                        self.module.name(ty)
                    )));
                }
                literal(Test::Int(*n))
            }
            P::Text(s) if ty == Ty::TEXT => literal(Test::Text(self.tree.strings[*s].clone())),
            P::Null if matches!(self.module.kind(ty), TyKind::Optional(_)) => literal(Test::Null),
            P::Bool(_) | P::Int(_) | P::Text(_) | P::Null => {
                return Err(pat.span.error(format!(
                    "literal pattern does not match {}",
                    self.module.describe(ty)
                )));
            }
            P::Any => PatternKind::Any,
            P::Bind(name) => {
                if scope
                    .insert(name.symbol, self.locals.remove(&name.symbol))
                    .is_some()
                {
                    return Err(name.span.error("duplicate local in pattern"));
                }
                self.bind(name, ty, false)?;
                // A caller may have a local with the same spelling as a binding
                // introduced by an inline switch expression.
                if self.function.is_some_and(|f| f.inline) {
                    self.locals.get_mut(&name.symbol).unwrap().id =
                        LocalId::Pattern(name.span.file, name.span.start);
                }
                PatternKind::Bind(self.locals[&name.symbol].id)
            }
            P::Case(name, fields) => {
                let TyKind::Named(n, _) = self.module.kind(ty) else {
                    return Err(pat.span.error("case pattern requires an enum"));
                };
                let data = &self.module.types[n];
                let text = &self.module.symbols[name.symbol];
                let Some((index, case)) = data
                    .cases
                    .iter()
                    .enumerate()
                    .find(|(_, c)| c.name.text == text)
                else {
                    return Err(name.span.error(format!("unknown enum case '{n}.{text}'")));
                };
                let types = self.module.payload_types(ty, index);
                let mut children = Vec::with_capacity(types.len());
                if let Some(fields) = fields {
                    if fields.len() != types.len() {
                        return Err(pat.span.error(format!(
                            "expected {} associated value(s), found {}",
                            types.len(),
                            fields.len()
                        )));
                    }
                    for ((label, child), (field, ty)) in
                        fields.iter().zip(case.fields.iter().zip(types))
                    {
                        if let Some(label) = label
                            && field.label.as_deref() != Some(&self.module.symbols[label.symbol])
                        {
                            return Err(label.span.error("incorrect associated value label"));
                        }
                        children.push(self.pattern(*child, ty, scope)?);
                    }
                } else {
                    children.extend(types.into_iter().map(|ty| Pattern {
                        ty,
                        kind: PatternKind::Any,
                    }));
                }
                PatternKind::Test(
                    Test::Case(index),
                    self.pool.borrow_mut().patterns.list(children),
                )
            }
        };
        Ok(Pattern { ty, kind })
    }

    pub(super) fn switch(
        &mut self,
        value: &ast::ExprId,
        arms: &[ast::Arm],
        if_case: bool,
    ) -> Result<Stmt> {
        let value = self.expr(value, None)?;
        self.switch_depth += usize::from(!if_case);
        let implicit_else = if_case && self.tree.statements[arms[1].body].is_empty();
        let checked = self.arms(&value, arms, implicit_else, |ctx, block| {
            ctx.block(&ctx.tree.statements[block])
        })?;
        self.switch_depth -= usize::from(!if_case);
        Ok(Stmt::Switch {
            value: self.alloc(value),
            arms: checked,
            conditional: if_case,
        })
    }

    pub(super) fn switch_expr(
        &self,
        id: ast::ExprId,
        arms: &[ast::Arm<ast::ExprId>],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        let subject = self.expr(&id, None)?;
        // An expression needs a writable lexical scope while retaining the
        // enclosing function's expression IDs, captures and async context.
        let mut child = Checker {
            traversing: self.traversing.clone(),
            module: self.module,
            tree: self.tree,
            owner: self.owner,
            generics: self.generics,
            function: self.function,
            locals: self.locals.clone(),
            receiver: self.receiver,
            result: self.result,
            in_closure: self.in_closure,
            is_async: self.is_async,
            initializing: self.initializing,
            loop_depth: self.loop_depth,
            switch_depth: self.switch_depth,
            bindings: Vec::new(),
            pool: self.pool.take().into(),
        };
        let mut result = hint.copied();
        let checked = child.arms(&subject, arms, false, |ctx, id| {
            let value = match result {
                Some(ty) => ctx.expected(&id, &ty)?,
                None => ctx.expr(&id, None)?,
            };
            if value.ty == Ty::UNIT {
                return Err(value
                    .span
                    .error("switch expression requires a value in each arm"));
            }
            result = Some(value.ty);
            Ok(ctx.alloc(value))
        });
        self.pool.replace(child.pool.into_inner());
        let checked = checked?;
        Ok(Expr {
            span,
            ty: result.expect("an exhaustive switch has at least one arm"),
            node: Node::Switch(self.alloc(subject), checked.into_boxed_slice()),
        })
    }

    fn arms<B: Copy, R>(
        &mut self,
        value: &Expr,
        arms: &[ast::Arm<B>],
        implicit_else: bool,
        mut body: impl FnMut(&mut Self, B) -> Result<R>,
    ) -> Result<Vec<Arm<R>>> {
        let mut checked = Vec::new();
        let mut covered = Vec::new();
        for arm in arms {
            let saved = self.bindings.len();
            let mut scope = BTreeMap::new();
            let pat = self.pattern(arm.pattern, value.ty, &mut scope)?;
            let pattern = self.pool.borrow_mut().patterns.alloc(pat);
            if coverage::missing(
                self.module,
                &self.pool.borrow(),
                value.ty,
                &covered,
                Some(pattern),
            )
            .is_none()
            {
                if implicit_else && !checked.is_empty() {
                    break;
                }
                return Err(arm.span.error("unreachable case"));
            }
            let guard = if let Some(id) = arm.guard {
                let guard = self.expected(&id, &Ty::BOOL)?;
                if self.pool.borrow().suspends(&guard) {
                    return Err(guard.span.error("a where guard must be synchronous"));
                }
                Some(self.alloc(guard))
            } else {
                covered.push(pattern);
                None
            };
            let body = body(self, arm.body)?;
            for name in self.bindings.drain(saved..) {
                self.locals.remove(&name);
            }
            for (name, previous) in scope {
                if let Some(binding) = previous {
                    self.locals.insert(name, binding);
                }
            }
            checked.push(Arm {
                pattern,
                guard,
                body,
            });
        }
        if let Some(witness) =
            coverage::missing(self.module, &self.pool.borrow(), value.ty, &covered, None)
        {
            return Err(value
                .span
                .error(format!("non-exhaustive switch, missing {witness}")));
        }
        Ok(checked)
    }
}

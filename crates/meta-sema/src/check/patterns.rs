//! Resolve patterns against the subject type before checking each arm.
use super::*;
use meta_syntax::Id;

impl Checker<'_> {
    fn pattern(&mut self, id: Id<ast::Pattern>, ty: Ty) -> Result<Pattern> {
        use ast::PatternKind as P;
        let pat = &self.tree.patterns[id];
        if let TyKind::Optional(inner) = self.module.kind(ty)
            && !matches!(pat.kind, P::Any | P::Bind(_) | P::Null)
        {
            let child = self.pattern(id, inner)?;
            let fields = self.pool.borrow_mut().patterns.list([child]);
            return Ok(Pattern {
                ty,
                kind: PatternKind::Test(Test::Present, fields),
            });
        }
        let literal = |test| PatternKind::Test(test, Default::default());
        let kind = match &pat.kind {
            P::Bool(b) if ty == Ty::BOOL => literal(Test::Bool(*b)),
            P::Int(n) if ty == Ty::I32 => literal(Test::Int(*n)),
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
                self.bind(name, ty, false)?;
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
                        children.push(self.pattern(*child, ty)?);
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
        let mut checked = Vec::new();
        let mut covered = Vec::new();
        self.switch_depth += 1;
        for arm in arms {
            let saved = self.bindings.len();
            let pat = self.pattern(arm.pattern, value.ty)?;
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
                if if_case && self.tree.statements[arm.body].is_empty() {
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
            let body = self.block(&self.tree.statements[arm.body])?;
            for name in self.bindings.drain(saved..) {
                self.locals.remove(&name);
            }
            checked.push(Arm {
                pattern,
                guard,
                body,
            });
        }
        self.switch_depth -= 1;
        if let Some(witness) =
            coverage::missing(self.module, &self.pool.borrow(), value.ty, &covered, None)
        {
            return Err(value
                .span
                .error(format!("non-exhaustive switch, missing {witness}")));
        }
        Ok(Stmt::Switch(self.alloc(value), checked))
    }
}

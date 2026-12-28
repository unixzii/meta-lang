//! Static operator dispatch. The result is a normal method call, including
//! the declaring receiver's type arguments for native bindings and inlining.
use super::*;
use crate::calls::substitute_receiver;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Exact,
    Upcast,
    Optional,
    FloatLiteral,
    OptionalFloatLiteral,
}

struct Candidate<'a> {
    method: &'a Function,
    subst: Substitution,
    // Operators take at most two explicit operands. The receiver is fixed.
    ranks: [Rank; 2],
}

impl Candidate<'_> {
    fn parameter(&self, module: &Module, index: usize) -> Ty {
        module
            .tcx
            .substitute(self.method.params[index].ty, &self.subst)
    }

    fn signature(&self, module: &Module) -> String {
        let params = (0..self.method.params.len())
            .map(|i| module.describe(self.parameter(module, i)))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}({params})", self.method.id.name)
    }

    // A better key conversion cannot compensate for a worse value conversion.
    fn beats(&self, other: &Self) -> bool {
        self.ranks != other.ranks && self.ranks.iter().zip(other.ranks).all(|(a, b)| *a <= b)
    }
}

impl Checker<'_> {
    pub(super) fn has_operator(&self, ty: Ty, op: Operator) -> bool {
        matches!(self.module.kind(*self.bound(&ty)), TyKind::Named(n, _) if self.module.types[n].operators.contains_key(&op))
    }

    pub(super) fn operator_call(
        &self,
        receiver: Expr,
        op: Operator,
        ids: &[ast::ExprId],
        span: Span,
    ) -> Result<Expr> {
        debug_assert_eq!(op.arity(), ids.len());
        let ty = *self.bound(&receiver.ty);
        let missing = || {
            span.error(format!(
                "type '{}' has no operator '{}'",
                self.module.describe(ty),
                op.spelling()
            ))
        };
        let TyKind::Named(name, _) = self.module.kind(ty) else {
            return Err(missing());
        };
        let data = &self.module.types[name];
        let bindings = data.operators.get(&op).ok_or_else(missing)?;
        if self.initializing && matches!(receiver.node, Node::This | Node::Super) {
            return Err(span.error("cannot call an instance method during initialization"));
        }

        let outer = substitute_receiver(self.module, data, &ty);
        let mut candidates = Vec::with_capacity(bindings.len());
        let mut inaccessible = None;
        for binding in bindings {
            let method = self.module.function(&binding.method);
            let view = self.module.tcx.substitute(binding.receiver, &outer);
            let owner = &self.module.types[self.module.name(view)];
            if let Err(error) = self.access(owner, &method.meta, span) {
                inaccessible = Some(error);
                continue;
            }
            candidates.push(Candidate {
                method,
                subst: substitute_receiver(self.module, owner, &view),
                ranks: [Rank::Exact; 2],
            });
        }
        if candidates.is_empty() {
            return Err(inaccessible.unwrap_or_else(missing));
        }

        let mut values = [None, None];
        for (i, id) in ids.iter().enumerate() {
            let first = candidates[0].parameter(self.module, i);
            if candidates
                .iter()
                .all(|c| c.parameter(self.module, i) == first)
            {
                values[i] = Some(self.expected(id, &first)?);
                continue;
            }
            let value = self.infer_operand(*id)?;
            let mut conversions = BTreeMap::new();
            for candidate in &candidates {
                let param = candidate.parameter(self.module, i);
                conversions
                    .entry(param)
                    .or_insert_with(|| self.conversion(*id, value.as_ref(), param));
            }
            if conversions.values().all(Option::is_none) {
                let found = value
                    .as_ref()
                    .map(|v| self.module.describe(v.ty))
                    .unwrap_or_else(|| "contextual expression".into());
                return Err(self.tree.exprs[*id].span.error(format!(
                    "no matching operator '{}' on '{name}' for argument {} of type {found}; candidates: {}",
                    op.spelling(), i + 1, signatures(&candidates, self.module)
                )));
            }
            candidates.retain_mut(|candidate| {
                let param = candidate.parameter(self.module, i);
                let Some(rank) = conversions[&param] else {
                    return false;
                };
                // A contextual switch can lift every arm to T? during a trial.
                // Prefer T when the same syntax also checks directly against T.
                let required = self.module.tcx.required(param);
                candidate.ranks[i] = if value.is_none()
                    && required != param
                    && conversions.get(&required) == Some(&Some(Rank::Exact))
                {
                    Rank::Optional
                } else {
                    rank
                };
                true
            });
            values[i] = value;
        }

        let mut best = candidates
            .iter()
            .filter(|c| !candidates.iter().any(|other| other.beats(c)));
        let chosen = best.next().unwrap();
        if best.next().is_some() {
            return Err(span.error(format!(
                "ambiguous operator '{}' on '{name}'; candidates: {}",
                op.spelling(),
                signatures(&candidates, self.module)
            )));
        }
        let mut args = Vec::with_capacity(ids.len());
        for (i, id) in ids.iter().enumerate() {
            let param = chosen.parameter(self.module, i);
            let arg = match values[i].take() {
                Some(value) if value.ty == param => value,
                Some(value)
                    if !matches!(
                        chosen.ranks[i],
                        Rank::FloatLiteral | Rank::OptionalFloatLiteral
                    ) =>
                {
                    self.coerce(value, &param)?
                }
                _ => self.expected(id, &param)?,
            };
            args.push(arg);
        }
        Ok(self.invoke_method(receiver, chosen.method, &chosen.subst, args, span))
    }

    // Independent inference gives identity(42) and integer-valued switches
    // their natural Int32 type. Keep successful IR, even for nested operators.
    fn infer_operand(&self, id: ast::ExprId) -> Result<Option<Expr>> {
        if matches!(
            self.tree.exprs[id].kind,
            E::Null | E::ImplicitCase(_) | E::Closure(_)
        ) {
            return Ok(None);
        }
        let checkpoint = self.pool.borrow().checkpoint();
        match self.expr(&id, None) {
            Ok(value) => Ok(Some(value)),
            Err(_) if self.accepts_hint(id) => {
                self.pool.borrow_mut().rewind(checkpoint);
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    fn accepts_hint(&self, id: ast::ExprId) -> bool {
        match self.tree.exprs[id].kind {
            E::Switch(..) => true,
            E::Integer(n) => n > i32::MAX as f64,
            E::Unary(Unary::Negate, child) => {
                matches!(self.tree.exprs[child].kind, E::Integer(n) if n > -(i32::MIN as f64))
            }
            E::Call { callee, types, .. } if self.tree.types[types].is_empty() => {
                match self.tree.exprs[callee].kind {
                    E::ImplicitCase(_) => true,
                    E::Member(obj, _) => self.enum_owner(obj).is_some(),
                    E::Name(n) => {
                        let name = &self.module.symbols[n];
                        self.module
                            .functions
                            .get(name)
                            .is_some_and(|f| !f.generics.is_empty())
                            || self
                                .module
                                .types
                                .get(name)
                                .is_some_and(|t| !t.generics.is_empty())
                    }
                    _ => false,
                }
            }
            E::Member(obj, _) => self.enum_owner(obj).is_some(),
            E::Await(call) => self.accepts_hint(call),
            _ => false,
        }
    }

    fn conversion(&self, id: ast::ExprId, value: Option<&Expr>, param: Ty) -> Option<Rank> {
        let actual = if let Some(value) = value {
            value.ty
        } else {
            // A failed trial must not introduce calls, captures or isolation
            // dependencies into the emitted function's expression pool.
            let checkpoint = self.pool.borrow().checkpoint();
            let probe = self.expr(&id, Some(&param));
            self.pool.borrow_mut().rewind(checkpoint);
            probe.ok()?.ty
        };
        if actual == param {
            return Some(Rank::Exact);
        }
        let required = self.module.tcx.required(param);
        if assignable(&actual, &param, self.module)
            || assignable(self.bound(&actual), &param, self.module)
        {
            return Some(
                if required != param && self.module.tcx.required(actual) == actual {
                    Rank::Optional
                } else {
                    Rank::Upcast
                },
            );
        }
        // As in an ordinary call, a literal may be typed as Float64. A
        // variable of type Int32 never receives an implicit numeric conversion.
        let literal = match self.tree.exprs[id].kind {
            E::Integer(_) => true,
            E::Unary(Unary::Negate, child) => matches!(self.tree.exprs[child].kind, E::Integer(_)),
            _ => false,
        };
        if literal && required == Ty::F64 {
            return Some(if param == required {
                Rank::FloatLiteral
            } else {
                Rank::OptionalFloatLiteral
            });
        }
        None
    }
}

fn signatures(candidates: &[Candidate<'_>], module: &Module) -> String {
    candidates
        .iter()
        .map(|c| c.signature(module))
        .collect::<Vec<_>>()
        .join(", ")
}

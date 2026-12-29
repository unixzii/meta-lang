//! Static dispatch shared by functions, methods, initializers and operators.
//! Only the winning declaration and its typed arguments reach the IR.
use super::*;
use crate::calls::{infer, infer_result};
use meta_syntax::ast::Argument;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Exact,
    Upcast,
    Optional,
    NumericLiteral,
    OptionalNumericLiteral,
}

// Keep operators and ordinary short calls allocation-free for rank storage.
enum Ranks {
    Short([Rank; 2]),
    Long(Vec<Rank>),
}

impl Ranks {
    fn new(arity: usize) -> Self {
        if arity <= 2 {
            Self::Short([Rank::Exact; 2])
        } else {
            Self::Long(vec![Rank::Exact; arity])
        }
    }

    fn as_slice(&self) -> &[Rank] {
        match self {
            Self::Short(ranks) => ranks,
            Self::Long(ranks) => ranks,
        }
    }

    fn set(&mut self, i: usize, rank: Rank) {
        match self {
            Self::Short(ranks) => ranks[i] = rank,
            Self::Long(ranks) => ranks[i] = rank,
        }
    }
}

struct Candidate<'a> {
    method: &'a Function,
    subst: Substitution,
    ranks: Ranks,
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

    // One better conversion cannot compensate for a worse one elsewhere.
    fn beats(&self, other: &Self) -> bool {
        let a = self.ranks.as_slice();
        let b = other.ranks.as_slice();
        if a == b {
            return self.method.type_params.is_empty() && !other.method.type_params.is_empty();
        }
        a.iter().zip(b).all(|(a, b)| a <= b)
    }
}

impl Checker<'_> {
    pub(super) fn has_operator(&self, ty: Ty, op: Operator) -> bool {
        self.views(ty).into_iter().any(|v| {
            self.module
                .nominal(v)
                .is_some_and(|data| data.operators.contains_key(&op))
        })
    }

    pub(super) fn operator_call(
        &self,
        receiver: Expr,
        op: Operator,
        ids: &[ast::ExprId],
        span: Span,
    ) -> Result<Expr> {
        debug_assert_eq!(op.arity(), ids.len());
        let ty = receiver.ty;
        let missing = || {
            span.error(format!(
                "type '{}' has no operator '{}'",
                self.module.describe(ty),
                op.spelling()
            ))
        };
        let name = self.module.name(receiver.ty);
        let mut bindings = Vec::new();
        for view in self.views(receiver.ty) {
            if let Some(table) = self.module.nominal(view).and_then(|d| d.operators.get(&op)) {
                for binding in table {
                    if !bindings
                        .iter()
                        .any(|(_, b): &(Ty, &OperatorBinding)| b.method == binding.method)
                    {
                        bindings.push((view, binding));
                    }
                }
            }
        }
        if self.initializing && matches!(receiver.node, Node::This | Node::Super) {
            return Err(span.error("cannot call an instance method during initialization"));
        }

        let mut candidates = Vec::with_capacity(bindings.len());
        let mut inaccessible = None;
        for &(view, binding) in &bindings {
            let outer = self.module.member_subst(view, receiver.ty);
            let method = self.module.function(&binding.method);
            let view = self.module.tcx.substitute(binding.receiver, &outer);
            let owner = &self.module.types[self.module.name(view)];
            if let Err(error) = self.access(owner, &method.meta, span) {
                inaccessible = Some(error);
                continue;
            }
            candidates.push(Candidate {
                method,
                subst: self.module.member_subst(view, receiver.ty),
                ranks: Ranks::new(ids.len()),
            });
        }
        if candidates.is_empty() {
            return Err(inaccessible.unwrap_or_else(missing));
        }

        let mut values = [None, None];
        let (chosen, args) =
            self.resolve(candidates, ids, &mut values[..ids.len()], span, || {
                format!("operator '{}' on '{name}'", op.spelling())
            })?;
        self.check_mutation(&receiver, chosen.method)?;
        let mut call = self.invoke_method(receiver, chosen.method, &chosen.subst, args, span);
        if op == Operator::IndexGet
            && let Some(pair) = bindings
                .iter()
                .find(|(_, b)| b.method == chosen.method.id)
                .and_then(|(_, b)| b.writable.as_ref())
            && self
                .access(
                    &self.module.types[pair.set.owner.as_ref().unwrap()],
                    &self.module.function(&pair.set).meta,
                    span,
                )
                .is_ok()
            && let Node::Call { target, .. } = &mut call.node
        {
            *target = Target::Index(pair.clone());
        }
        Ok(call)
    }

    pub(crate) fn named_call<'a>(
        &self,
        name: &str,
        variants: Vec<(&'a Function, Substitution)>,
        args: &[Argument],
        types: &[Ty],
        hint: Option<&Ty>,
        span: Span,
    ) -> Result<(&'a Function, Substitution, Vec<Expr>)> {
        let ids = args.iter().map(|a| a.value).collect::<Vec<_>>();
        let mut values = vec![None; args.len()];
        let mut candidates = Vec::new();
        for (method, mut subst) in variants {
            if method.params.len() != args.len()
                || method.params.iter().zip(args).any(|(p, a)| {
                    a.label
                        .is_some_and(|l| self.module.symbols[l.symbol] != p.name.text)
                })
            {
                continue;
            }
            let generics = if method.is_init() {
                &self.module.types[method.id.owner.as_ref().unwrap()].type_params
            } else {
                &method.type_params
            };
            if !types.is_empty() {
                if generics.len() != types.len() {
                    continue;
                }
                subst.extend(generics.iter().copied().zip(types.iter().copied()));
            } else if !generics.is_empty() {
                // Infer from inputs before using any remaining generic result context.
                let mut order: Vec<_> = method.params.iter().enumerate().collect();
                order.sort_by_key(|(i, _)| self.literal_priority(ids[*i]));
                for (i, param) in order {
                    if !generics
                        .iter()
                        .any(|p| !subst.contains_key(p) && self.module.tcx.contains(param.ty, *p))
                    {
                        continue;
                    }
                    if values[i].is_none() {
                        values[i] = self.infer_operand(ids[i])?;
                    }
                    if let Some(value) = &values[i] {
                        infer(self.module, &param.ty, &value.ty, &mut subst);
                    }
                }
                if let Some(expected) = hint {
                    let result = if method.is_init() {
                        self.module.types[method.id.owner.as_ref().unwrap()].ty
                    } else {
                        method.result
                    };
                    infer_result(self.module, result, *expected, &mut subst);
                }
                self.infer_bounds(method, &mut subst);
                if generics.iter().any(|p| !subst.contains_key(p)) {
                    let checkpoint = self.pool.borrow().checkpoint();
                    let trial = self.infer_signature(method, generics, args, span, subst);
                    self.pool.borrow_mut().rewind(checkpoint);
                    let Ok(inferred) = trial else { continue };
                    subst = inferred;
                }
            }
            if self.check_bounds(method, &subst, span).is_err()
                || crate::bounds::check_arguments(self.module, generics, &subst, span).is_err()
            {
                continue;
            }
            candidates.push(Candidate {
                method,
                subst,
                ranks: Ranks::new(ids.len()),
            });
        }
        if candidates.is_empty() {
            return Err(span.error(format!(
                "no matching overload for '{name}' with {} argument(s)",
                args.len()
            )));
        }
        let (chosen, args) = self.resolve(candidates, &ids, &mut values, span, || {
            format!("overload for '{name}'")
        })?;
        Ok((chosen.method, chosen.subst, args))
    }

    fn resolve<'a>(
        &self,
        mut candidates: Vec<Candidate<'a>>,
        ids: &[ast::ExprId],
        values: &mut [Option<Expr>],
        span: Span,
        description: impl Fn() -> String,
    ) -> Result<(Candidate<'a>, Vec<Expr>)> {
        for (i, id) in ids.iter().enumerate() {
            let first = candidates[0].parameter(self.module, i);
            if values[i].is_none()
                && candidates
                    .iter()
                    .all(|c| c.parameter(self.module, i) == first)
            {
                values[i] = Some(self.expected(id, &first)?);
                continue;
            }
            let value = match values[i].take() {
                Some(value) => Some(value),
                None => self.infer_operand(*id)?,
            };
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
                    "no matching {} for argument {} of type {found}; candidates: {}",
                    description(),
                    i + 1,
                    signatures(&candidates, self.module)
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
                let rank = if value.is_none()
                    && required != param
                    && conversions.get(&required) == Some(&Some(Rank::Exact))
                {
                    Rank::Optional
                } else {
                    rank
                };
                candidate.ranks.set(i, rank);
                true
            });
            values[i] = value;
        }

        let mut best = candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| !candidates.iter().any(|other| other.beats(c)));
        let (winner, _) = best.next().unwrap();
        if best.next().is_some() {
            return Err(span.error(format!(
                "ambiguous {}; candidates: {}",
                description(),
                signatures(&candidates, self.module)
            )));
        }
        let chosen = candidates.swap_remove(winner);
        let mut args = Vec::with_capacity(ids.len());
        for (i, id) in ids.iter().enumerate() {
            let param = chosen.parameter(self.module, i);
            let arg = match values[i].take() {
                Some(value) if value.ty == param => value,
                Some(value)
                    if !matches!(
                        chosen.ranks.as_slice()[i],
                        Rank::NumericLiteral | Rank::OptionalNumericLiteral
                    ) =>
                {
                    self.coerce(value, &param)?
                }
                _ => self.expected(id, &param)?,
            };
            args.push(arg);
        }
        Ok((chosen, args))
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

    pub(crate) fn accepts_hint(&self, id: ast::ExprId) -> bool {
        match self.tree.exprs[id].kind {
            E::Switch(..) => true,
            E::Name(n) => {
                self.module
                    .functions
                    .overloads(&self.module.symbols[n])
                    .len()
                    > 1
            }
            E::Integer(_) | E::Float(_) | E::Unary(Unary::Negate, _) => self.is_literal(id),
            E::Call { callee, types, .. } if self.tree.types[types].is_empty() => {
                match self.tree.exprs[callee].kind {
                    E::ImplicitCase(_) => true,
                    E::Member(..) => true,
                    E::Name(n) => {
                        let name = &self.module.symbols[n];
                        self.module
                            .functions
                            .overloads(name)
                            .iter()
                            .any(|f| !f.generics.is_empty())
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
        if assignable(&actual, &param, self.module) {
            return Some(
                if required != param && self.module.tcx.required(actual) == actual {
                    Rank::Optional
                } else {
                    Rank::Upcast
                },
            );
        }
        if self.literal_fits(id, required) {
            return Some(if param == required {
                Rank::NumericLiteral
            } else {
                Rank::OptionalNumericLiteral
            });
        }
        None
    }

    // Only literals can adopt another numeric type. Discard out-of-range
    // candidates before comparing their ranks.
    pub(crate) fn literal_fits(&self, id: ast::ExprId, required: Ty) -> bool {
        self.is_literal(id)
            && required.numeric()
            && self
                .expr(&id, Some(&required))
                .is_ok_and(|v| v.ty == required)
    }
}

fn signatures(candidates: &[Candidate<'_>], module: &Module) -> String {
    candidates
        .iter()
        .map(|c| c.signature(module))
        .collect::<Vec<_>>()
        .join(", ")
}

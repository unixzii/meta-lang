//! Inline after type checking. Substitute resolved parameters, never source text.
use std::collections::BTreeMap;
use std::rc::Rc;

use meta_syntax::Result;

use crate::{
    Block, Expr, ExprId, ExprPool, FunctionId, LocalId, Module, Node, Stmt, Substitution, Target,
};

struct Template {
    params: Vec<LocalId>,
    generics: Vec<crate::Ty>,
    body: ExprId,
    pool: ExprPool,
}

#[derive(Default)]
struct Expander {
    tcx: Rc<crate::TypeContext>,
    templates: BTreeMap<Rc<FunctionId>, Rc<Template>>,
    dest: ExprPool,
    active: Vec<Rc<FunctionId>>,
    next_temp: usize,
    expansions: usize,
}

#[derive(Default)]
struct Context {
    values: BTreeMap<Option<LocalId>, Expr>,
    types: Substitution,
}

pub fn expand_inline(module: &mut Module) -> Result<()> {
    let mut pass = Expander {
        tcx: module.tcx.clone(),
        ..Default::default()
    };
    for function in module.functions().filter(|f| f.inline) {
        let body = match function.body.as_slice() {
            [Stmt::Return(Some(value))] => *value,
            // A forwarding setter is a single Unit call after operator resolution.
            [Stmt::Expr(call)]
                if function.result == crate::Ty::UNIT
                    && function.pool.nodes[*call].ty == crate::Ty::UNIT =>
            {
                *call
            }
            _ => {
                return Err(function.name.span.error(
                    "an inline function must return one expression or forward one Unit call",
                ));
            }
        };
        pass.templates.insert(
            function.id.clone(),
            Rc::new(Template {
                params: function
                    .params
                    .iter()
                    .map(|p| LocalId::User(module.symbols.lookup(&p.name.text).unwrap()))
                    .collect(),
                generics: function
                    .id
                    .owner
                    .as_ref()
                    .into_iter()
                    .flat_map(|n| module.types[n].type_params.iter())
                    .chain(&function.type_params)
                    .copied()
                    .collect(),
                body,
                pool: function.pool.clone(),
            }),
        );
    }
    if pass.templates.is_empty() {
        return Ok(());
    }
    for function in module.functions_mut().filter(|f| f.pool.needs_inline) {
        pass.block(&function.pool, &mut function.body)?;
        function.pool = std::mem::take(&mut pass.dest);
    }
    Ok(())
}

impl Expander {
    fn block(&mut self, src: &ExprPool, block: &mut Block) -> Result<()> {
        let original = std::mem::take(block);
        block.reserve(original.len());
        for mut stmt in original {
            match &mut stmt {
                Stmt::Local { value, .. } | Stmt::Expr(value) | Stmt::Return(Some(value)) => {
                    self.root(src, value, Some(block))?;
                }
                Stmt::Assign { target, value, .. } => {
                    self.root(src, target, None)?;
                    self.root(src, value, None)?;
                }
                Stmt::If {
                    condition, yes, no, ..
                } => {
                    self.root(src, condition, Some(block))?;
                    self.block(src, yes)?;
                    self.block(src, no)?;
                }
                Stmt::While(expr, body)
                | Stmt::ForEach {
                    source: expr, body, ..
                } => {
                    self.root(src, expr, None)?;
                    self.block(src, body)?;
                }
                Stmt::Switch {
                    value: expr, arms, ..
                } => {
                    self.root(src, expr, Some(block))?;
                    for arm in arms {
                        let pattern =
                            self.pattern(src, &src.patterns[arm.pattern], &Context::default());
                        arm.pattern = self.dest.patterns.alloc(pattern);
                        if let Some(guard) = &mut arm.guard {
                            self.root(src, guard, None)?;
                        }
                        self.block(src, &mut arm.body)?;
                    }
                }
                Stmt::Break | Stmt::Continue | Stmt::Return(None) => {}
            }
            block.push(stmt);
        }
        Ok(())
    }

    fn pattern(&mut self, src: &ExprPool, pat: &crate::Pattern, ctx: &Context) -> crate::Pattern {
        let mut pat = pat.clone();
        pat.ty = self.tcx.substitute(pat.ty, &ctx.types);
        if let crate::PatternKind::Test(_, fields) = &mut pat.kind {
            let children = src.patterns[*fields]
                .iter()
                .map(|p| self.pattern(src, p, ctx))
                .collect::<Vec<_>>();
            *fields = self.dest.patterns.list(children);
        }
        pat
    }

    fn root(&mut self, src: &ExprPool, id: &mut ExprId, block: Option<&mut Block>) -> Result<()> {
        self.expansions = 0;
        let mut value = self.expand(src, &src.nodes[*id], &Context::default())?;
        if let Some(block) = block {
            promote(&mut self.dest, &mut value, block);
        }
        *id = self.dest.nodes.alloc(value);
        Ok(())
    }

    fn child(&mut self, src: &ExprPool, id: ExprId, ctx: &Context) -> Result<ExprId> {
        let child = self.expand(src, &src.nodes[id], ctx)?;
        Ok(self.dest.nodes.alloc(child))
    }

    /// All child IDs in the result refer to the destination. Arguments already
    /// expanded in the caller must never be looked up in a template's pool.
    fn expand(&mut self, src: &ExprPool, input: &Expr, ctx: &Context) -> Result<Expr> {
        let mut expr = input.clone();
        expr.ty = self.tcx.substitute(expr.ty, &ctx.types);
        match &mut expr.node {
            Node::Switch(value, arms) => {
                *value = self.child(src, *value, ctx)?;
                for arm in arms {
                    let pattern = self.pattern(src, &src.patterns[arm.pattern], ctx);
                    arm.pattern = self.dest.patterns.alloc(pattern);
                    arm.guard = arm.guard.map(|g| self.child(src, g, ctx)).transpose()?;
                    arm.body = self.child(src, arm.body, ctx)?;
                }
            }
            Node::Closure(closure) => {
                for capture in &mut closure.captures {
                    capture.value = self.child(src, capture.value, ctx)?;
                }
                if closure.pool.needs_inline {
                    let outer = std::mem::take(&mut self.dest);
                    self.block(&closure.pool, &mut closure.body)?;
                    closure.pool = std::mem::replace(&mut self.dest, outer);
                }
            }
            Node::FunctionRef(_) | Node::WeakRead(_) | Node::StaticField { .. } => {}
            Node::Local(name) => {
                if let Some(actual) = ctx.values.get(&Some(*name)) {
                    return Ok(actual.clone());
                }
            }
            Node::This => {
                if let Some(actual) = ctx.values.get(&None) {
                    return Ok(actual.clone());
                }
            }
            Node::Binary(_, a, b) => {
                *a = self.child(src, *a, ctx)?;
                *b = self.child(src, *b, ctx)?;
            }
            Node::Unary(_, id) | Node::Coerce(id) | Node::Field { receiver: id, .. } => {
                *id = self.child(src, *id, ctx)?;
            }
            Node::Call {
                target,
                receiver,
                args,
                types,
                ..
            } => {
                let recv = receiver
                    .map(|id| self.expand(src, &src.nodes[id], ctx))
                    .transpose()?;
                let values = src.nodes[*args]
                    .iter()
                    .map(|arg| self.expand(src, arg, ctx))
                    .collect::<Result<Vec<_>>>()?;
                let type_args = src.types[*types]
                    .iter()
                    .map(|&ty| self.tcx.substitute(ty, &ctx.types));
                if let Target::Function(id) = target
                    && let Some(template) = self.templates.get(id).cloned()
                {
                    if self.active.contains(id) {
                        return Err(expr
                            .span
                            .error(format!("recursive inline call to '{}'", id.name)));
                    }
                    self.expansions += 1;
                    if self.active.len() >= 48 || self.expansions > 4096 {
                        return Err(expr.span.error("inline expansion limit exceeded"));
                    }
                    let mut inner = Context {
                        values: BTreeMap::new(),
                        types: template.generics.iter().copied().zip(type_args).collect(),
                    };
                    let mut bindings = Vec::new();
                    // Evaluate the receiver first and preserve effects of unused parameters.
                    let recv = recv.map(|r| (None, r));
                    for (name, actual) in recv
                        .into_iter()
                        .chain(template.params.iter().copied().map(Some).zip(values))
                    {
                        let actual = match actual.node {
                            Node::This => actual,
                            Node::Local(
                                LocalId::User(_)
                                | LocalId::Temp(_)
                                | LocalId::Capture(_)
                                | LocalId::Pattern(..),
                            )
                            | Node::Int(_)
                            | Node::Float(_)
                            | Node::Text(_)
                            | Node::Bool(_)
                            | Node::Null => actual,
                            _ => {
                                let temp = LocalId::Temp(self.next_temp);
                                self.next_temp += 1;
                                let reference = Expr {
                                    span: actual.span,
                                    ty: actual.ty,
                                    node: Node::Local(temp),
                                };
                                bindings.push((temp, self.dest.nodes.alloc(actual)));
                                reference
                            }
                        };
                        inner.values.insert(name, actual);
                    }
                    self.active.push(id.clone());
                    let body =
                        self.expand(&template.pool, &template.pool.nodes[template.body], &inner)?;
                    self.active.pop();
                    expr.node = if bindings.is_empty() {
                        body.node
                    } else {
                        Node::Scope(bindings, self.dest.nodes.alloc(body))
                    };
                } else {
                    *receiver = recv.map(|r| self.dest.nodes.alloc(r));
                    *args = self.dest.nodes.list(values);
                    *types = self.dest.types.list(type_args);
                }
            }
            Node::Scope(..) => unreachable!("scopes are introduced by expansion"),
            Node::Int(_)
            | Node::Float(_)
            | Node::Bool(_)
            | Node::Text(_)
            | Node::Null
            | Node::Super => {}
        }
        Ok(expr)
    }
}

// Lift only an unconditionally evaluated expression at a statement boundary.
// Expressions inside short-circuit operands and loop conditions must stay
// scoped: a prelude would run too early or too few times.
fn promote(pool: &mut ExprPool, value: &mut Expr, block: &mut Block) {
    while matches!(value.node, Node::Scope(..)) {
        let Node::Scope(bindings, body) = std::mem::replace(&mut value.node, Node::Null) else {
            unreachable!()
        };
        for (name, mut argument) in bindings {
            if matches!(pool.nodes[argument].node, Node::Scope(..)) {
                let mut nested = pool.nodes[argument].clone();
                promote(pool, &mut nested, block);
                argument = pool.nodes.alloc(nested);
            }
            if reads(pool, &pool.nodes[body], &name) {
                block.push(Stmt::Local {
                    name,
                    mutable: false,
                    ty: pool.nodes[argument].ty,
                    value: argument,
                });
            } else {
                block.push(Stmt::Expr(argument));
            }
        }
        *value = pool.nodes[body].clone();
    }
}

fn reads(pool: &ExprPool, expr: &Expr, name: &LocalId) -> bool {
    match &expr.node {
        Node::Switch(value, arms) => {
            let used = |id| reads(pool, &pool.nodes[id], name);
            used(*value)
                || arms
                    .iter()
                    .any(|arm| arm.guard.is_some_and(used) || used(arm.body))
        }
        Node::Closure(c) => c
            .captures
            .iter()
            .any(|item| reads(pool, &pool.nodes[item.value], name)),
        Node::FunctionRef(_) | Node::WeakRead(_) | Node::StaticField { .. } => false,
        Node::Local(n) => n == name,
        Node::Unary(_, inner)
        | Node::Coerce(inner)
        | Node::Field {
            receiver: inner, ..
        } => reads(pool, &pool.nodes[*inner], name),
        Node::Call { receiver, args, .. } => {
            receiver
                .as_ref()
                .is_some_and(|r| reads(pool, &pool.nodes[*r], name))
                || pool.nodes[*args].iter().any(|a| reads(pool, a, name))
        }
        Node::Binary(_, lhs, rhs) => {
            reads(pool, &pool.nodes[*lhs], name) || reads(pool, &pool.nodes[*rhs], name)
        }
        Node::Scope(bindings, result) => {
            bindings
                .iter()
                .any(|(_, e)| reads(pool, &pool.nodes[*e], name))
                || reads(pool, &pool.nodes[*result], name)
        }
        Node::Int(_)
        | Node::Float(_)
        | Node::Text(_)
        | Node::Bool(_)
        | Node::Null
        | Node::This
        | Node::Super => false,
    }
}

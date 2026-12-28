//! Inline after type checking. Substitute resolved parameters, never source text.
use std::collections::BTreeMap;

use meta_syntax::Result;

use crate::{Block, Expr, FunctionId, LocalId, Module, Node, Stmt, Substitution, Target};

struct Template {
    params: Vec<LocalId>,
    generics: Vec<crate::Ty>,
    body: Expr,
}

#[derive(Default)]
struct Expander {
    tcx: std::rc::Rc<crate::TypeContext>,
    templates: BTreeMap<FunctionId, Template>,
    active: Vec<FunctionId>,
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
        let [Stmt::Return(Some(body))] = function.body.as_slice() else {
            return Err(function
                .name
                .span
                .error("an inline function must return one expression"));
        };
        pass.templates.insert(
            function.id.clone(),
            Template {
                params: function
                    .params
                    .iter()
                    .map(|p| LocalId::User(module.symbols.lookup(&p.name.text).unwrap()))
                    .collect(),
                generics: function
                    .id
                    .owner
                    .as_ref()
                    .map(|n| module.types[n].type_params.clone())
                    .unwrap_or_else(|| function.type_params.clone()),
                body: body.clone(),
            },
        );
    }
    if pass.templates.is_empty() {
        return Ok(());
    }
    for function in module.functions_mut() {
        if let Some(args) = &mut function.super_args {
            for expr in args {
                pass.root(expr)?;
            }
        }
        pass.block(&mut function.body)?;
    }
    for ty in module.types.values_mut() {
        for field in &mut ty.fields {
            if let Some(value) = &mut field.initial {
                pass.root(value)?;
            }
        }
    }
    Ok(())
}

impl Expander {
    fn block(&mut self, block: &mut Block) -> Result<()> {
        let original = std::mem::take(block);
        block.reserve(original.len());
        for mut stmt in original {
            match &mut stmt {
                Stmt::Local { value, .. } | Stmt::Expr(value) | Stmt::Return(Some(value)) => {
                    self.root(value)?;
                    promote(value, block);
                }
                Stmt::Assign { target, value } => {
                    self.root(target)?;
                    self.root(value)?;
                }
                Stmt::If {
                    condition, yes, no, ..
                } => {
                    self.root(condition)?;
                    promote(condition, block);
                    self.block(yes)?;
                    self.block(no)?;
                }
                Stmt::While(expr, body) => {
                    self.root(expr)?;
                    self.block(body)?;
                }
                Stmt::Switch(expr, arms) => {
                    self.root(expr)?;
                    promote(expr, block);
                    for arm in arms {
                        self.block(&mut arm.body)?;
                    }
                }
                Stmt::Break | Stmt::Continue | Stmt::Return(None) => {}
            }
            block.push(stmt);
        }
        Ok(())
    }

    fn root(&mut self, expr: &mut Expr) -> Result<()> {
        self.expansions = 0;
        self.expand(expr, &Context::default())
    }

    fn expand(&mut self, expr: &mut Expr, ctx: &Context) -> Result<()> {
        if !ctx.types.is_empty() {
            expr.ty = self.tcx.substitute(expr.ty, &ctx.types);
        }
        match &mut expr.node {
            Node::Local(name) => {
                if let Some(actual) = ctx.values.get(&Some(*name)) {
                    *expr = actual.clone();
                }
            }
            Node::This => {
                if let Some(actual) = ctx.values.get(&None) {
                    *expr = actual.clone();
                }
            }
            Node::Binary(_, lhs, rhs) => {
                self.expand(lhs, ctx)?;
                self.expand(rhs, ctx)?;
            }
            Node::Unary(_, inner)
            | Node::Coerce(inner)
            | Node::Field {
                receiver: inner, ..
            } => {
                self.expand(inner, ctx)?;
            }
            Node::Call {
                target,
                receiver,
                args,
                types,
            } => {
                if let Some(recv) = receiver {
                    self.expand(recv, ctx)?;
                }
                for arg in args.iter_mut() {
                    self.expand(arg, ctx)?;
                }
                for ty in types.iter_mut() {
                    *ty = self.tcx.substitute(*ty, &ctx.types);
                }
                let Target::Function(id) = target else {
                    return Ok(());
                };
                let Some(template) = self.templates.get(id) else {
                    return Ok(());
                };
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
                    types: template
                        .generics
                        .iter()
                        .cloned()
                        .zip(types.iter().cloned())
                        .collect(),
                };
                let mut bindings = Vec::new();
                // Bind the receiver first, even if the body never reads it. A scope
                // is an expression so it cannot escape a short-circuit operand.
                let recv = receiver.take().map(|r| (None, *r));
                for (name, actual) in recv.into_iter().chain(
                    template
                        .params
                        .iter()
                        .copied()
                        .map(Some)
                        .zip(args.drain(..)),
                ) {
                    let actual = match actual.node {
                        Node::Local(_)
                        | Node::This
                        | Node::Int(_)
                        | Node::Float(_)
                        | Node::Text(_)
                        | Node::Bool(_)
                        | Node::Case(_)
                        | Node::Null => actual,
                        _ => {
                            let temp = LocalId::Temp(self.next_temp);
                            self.next_temp += 1;
                            let reference = Expr {
                                span: actual.span,
                                ty: actual.ty,
                                node: Node::Local(temp),
                            };
                            bindings.push((temp, actual));
                            reference
                        }
                    };
                    inner.values.insert(name, actual);
                }
                let mut body = template.body.clone();
                self.active.push(id.clone());
                self.expand(&mut body, &inner)?;
                self.active.pop();
                expr.node = if bindings.is_empty() {
                    body.node
                } else {
                    Node::Scope(bindings, Box::new(body))
                };
            }
            Node::Scope(..)
            | Node::Int(_)
            | Node::Float(_)
            | Node::Bool(_)
            | Node::Text(_)
            | Node::Null
            | Node::Case(_)
            | Node::Super => {}
        }
        Ok(())
    }
}

// Lift only an unconditionally evaluated expression at a statement boundary.
// Expressions inside short-circuit operands and loop conditions must stay
// scoped: a prelude would run too early or too few times.
fn promote(value: &mut Expr, block: &mut Block) {
    while matches!(value.node, Node::Scope(..)) {
        let Node::Scope(bindings, body) = std::mem::replace(&mut value.node, Node::Null) else {
            unreachable!()
        };
        for (name, mut argument) in bindings {
            promote(&mut argument, block);
            if reads(&body, &name) {
                block.push(Stmt::Local {
                    name,
                    mutable: false,
                    ty: argument.ty,
                    value: argument,
                });
            } else {
                block.push(Stmt::Expr(argument));
            }
        }
        *value = *body;
    }
}

fn reads(expr: &Expr, name: &LocalId) -> bool {
    match &expr.node {
        Node::Local(n) => n == name,
        Node::Unary(_, inner)
        | Node::Coerce(inner)
        | Node::Field {
            receiver: inner, ..
        } => reads(inner, name),
        Node::Call { receiver, args, .. } => {
            receiver.as_ref().is_some_and(|r| reads(r, name)) || args.iter().any(|a| reads(a, name))
        }
        Node::Binary(_, lhs, rhs) => reads(lhs, name) || reads(rhs, name),
        Node::Scope(bindings, result) => {
            bindings.iter().any(|(_, e)| reads(e, name)) || reads(result, name)
        }
        Node::Int(_)
        | Node::Float(_)
        | Node::Text(_)
        | Node::Bool(_)
        | Node::Null
        | Node::This
        | Node::Super
        | Node::Case(_) => false,
    }
}

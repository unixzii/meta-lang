//! A closure inherits lexical bindings, never the enclosing return or loop targets.
use super::*;

impl Checker<'_> {
    pub(crate) fn closure(
        &self,
        syntax: &ast::Closure,
        span: Span,
        inputs: Option<&[Ty]>,
        result: Option<Ty>,
        contextual_async: bool,
    ) -> Result<Expr> {
        if self.function.is_some_and(|f| f.inline) {
            return Err(span.error("closure literals inside inline functions are unsupported"));
        }
        if inputs.is_some_and(|args| args.len() != syntax.params.len()) {
            return Err(span.error("closure parameter count does not match the function type"));
        }
        // Only the expected signature can infer async. An enclosing async
        // function must never grant suspension to a synchronous callback.
        let is_async = syntax.is_async || contextual_async;
        let mut child = Checker {
            is_async,
            module: self.module,
            tree: self.tree,
            owner: self.owner,
            generics: self.generics,
            function: self.function,
            locals: self.locals.clone(),
            receiver: self.receiver,
            initializing: self.initializing,
            result,
            in_closure: true,
            bindings: Vec::new(),
            pool: Default::default(),
            loop_depth: 0,
            switch_depth: 0,
        };
        let mut names = BTreeSet::new();
        let mut captures = Vec::new();
        for item in &syntax.captures {
            types::check_name(&item.name, &self.module.symbols)?;
            if !names.insert(item.name.symbol) {
                return Err(item.name.span.error("duplicate capture"));
            }
            // Every initializer uses the outer scope, including [x = x].
            let value = self.expr(&item.value, None)?;
            if value.ty == Ty::UNIT {
                return Err(value.span.error("cannot capture Unit"));
            }
            let ty = if item.weak {
                let inner = self.module.tcx.required(value.ty);
                if !reference(&inner, self.module) {
                    return Err(value.span.error("weak capture requires a class"));
                }
                self.module.tcx.optional(inner)
            } else {
                value.ty
            };
            if item.receiver {
                child.receiver = Some(item.name.symbol);
            }
            let id = LocalId::Capture(item.name.span.start);
            child.locals.insert(
                item.name.symbol,
                Binding {
                    ty,
                    id,
                    weak: item.weak,
                },
            );
            captures.push(Capture {
                name: id,
                weak: item.weak,
                value: self.alloc(value),
            });
        }

        let mut params = Vec::new();
        let mut types = Vec::new();
        for (index, (name, annotation)) in syntax.params.iter().enumerate() {
            types::check_name(name, &self.module.symbols)?;
            if !names.insert(name.symbol) {
                return Err(name.span.error("duplicate closure parameter or capture"));
            }
            let expected = inputs.map(|args| args[index]);
            let ty = if let Some(annotation) = annotation {
                let ty = types::value_type(self.module, self.generics, annotation)?;
                if expected.is_some_and(|t| ty != t) {
                    return Err(name.span.error("closure parameter type mismatch"));
                }
                ty
            } else {
                expected.ok_or_else(|| name.span.error("cannot infer closure parameter type"))?
            };
            child
                .locals
                .insert(name.symbol, Binding::local(name.symbol, ty, false));
            params.push(name.symbol);
            types.push(ty);
        }

        let statements = &self.tree.statements[syntax.body];
        let body = if let [
            ast::Stmt {
                kind: S::Expr(id), ..
            },
        ] = statements
        {
            let value = match result {
                Some(ty) if ty != Ty::UNIT => child.expected(id, &ty)?,
                _ => child.expr(id, None)?,
            };
            if result == Some(Ty::UNIT) || value.ty == Ty::UNIT {
                if !matches!(value.node, Node::Call { .. }) {
                    return Err(span.error("expected a call in a Unit closure"));
                }
                vec![Stmt::Expr(child.alloc(value))]
            } else {
                child.result = Some(value.ty);
                vec![Stmt::Return(Some(child.alloc(value)))]
            }
        } else {
            child.block(statements)?
        };
        let result = child.result.unwrap_or(Ty::UNIT);
        if result != Ty::UNIT && !returns(&body) {
            return Err(span.error("not all closure paths return a value"));
        }
        let mut pool = child.pool.into_inner();
        // Reading this in a value method captures the value at the time the
        // closure was made. Nested closures put their captures in this pool too.
        if let Some(owner) = self.owner
            && owner.kind == Kind::Struct
            && owner.fields.iter().any(|f| f.mutable)
        {
            let name = LocalId::Capture(span.start);
            let mut receiver = None;
            for expr in pool.nodes.as_mut_slice() {
                if matches!(expr.node, Node::This) {
                    receiver.get_or_insert_with(|| self.alloc(expr.clone()));
                    expr.node = Node::Local(name);
                }
            }
            if let Some(value) = receiver {
                captures.push(Capture {
                    name,
                    weak: false,
                    value,
                });
            }
        }
        self.pool.borrow_mut().needs_inline |= pool.needs_inline;
        Ok(Expr {
            span,
            ty: self.module.tcx.function(&types, result, is_async),
            node: Node::Closure(Box::new(Closure {
                captures,
                params,
                pool,
                body,
            })),
        })
    }
}

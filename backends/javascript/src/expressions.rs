use super::*;
use operations::{convert, int_literal, normalize, wide};

impl<'a> Generator<'a> {
    /// Most leaf references can point straight into the session's symbol table.
    pub fn operand(&mut self, pool: &ExprPool, expr: &Expr) -> std::borrow::Cow<'a, str> {
        match expr.node {
            Node::Local(LocalId::User(name) | LocalId::Mutable(name)) => {
                escaped(&self.module.symbols[name])
            }
            Node::Bool(true) => "true".into(),
            Node::Bool(false) => "false".into(),
            _ => self.expr(pool, expr).into(),
        }
    }

    pub fn args(&mut self, pool: &ExprPool, args: &[Expr]) -> String {
        args.iter()
            .map(|a| self.expr(pool, a))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Save the receiver and key before evaluating a compound update.
    /// The selected getter precedes the right-hand side and the setter follows it.
    pub(super) fn assignment(
        &mut self,
        pool: &ExprPool,
        target: &Expr,
        op: Option<Binary>,
        value: &Expr,
        w: &mut Writer,
    ) {
        let rhs = self.expr(pool, value);
        let update = |old: String| match op {
            Some(op) => self.binary(op, target.ty, &old, &rhs),
            None => rhs.clone(),
        };
        match &target.node {
            Node::Call {
                target: Target::Index(pair),
                receiver: Some(base),
                args,
                ..
            } => {
                let recv = self.temp();
                let key = self.temp();
                let ty = pool.nodes[*base].ty;
                w.line(format!(
                    "const {recv} = {};",
                    self.expr(pool, &pool.nodes[*base])
                ));
                w.line(format!(
                    "const {key} = {};",
                    self.expr(pool, &pool.nodes[*args][0])
                ));
                let old = self.call(
                    self.module.function(&pair.get),
                    ty,
                    Some(&recv),
                    std::slice::from_ref(&key),
                );
                let new = if let Some(op) = op {
                    self.binary(op, target.ty, &old, &rhs)
                } else {
                    rhs
                };
                let store = self.call(
                    self.module.function(&pair.set),
                    ty,
                    Some(&recv),
                    &[key, new],
                );
                w.line(format!("{store};"));
            }
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let recv = self.temp();
                let data = &self.module.types[&self.module.symbols[*owner]];
                let field = data.field(&self.module.symbols[*name]).unwrap();
                let place = format!("{recv}.{}", member(&field.meta, &field.name.text));
                w.line(format!(
                    "const {recv} = {};",
                    self.expr(pool, &pool.nodes[*receiver])
                ));
                let read = if field.meta.host || data.meta.exported {
                    self.boundary(target.ty, &place, true)
                } else {
                    place.clone()
                };
                let new = if let Some(op) = op {
                    self.binary(op, target.ty, &read, &rhs)
                } else {
                    rhs
                };
                w.line(format!("{place} = {new};"));
            }
            Node::Local(id) => {
                let place = local(&id.name(self.module));
                w.line(format!("{place} = {};", update(place.clone())));
            }
            _ => unreachable!("validated writable location"),
        }
    }

    pub fn expr(&mut self, pool: &ExprPool, expr: &Expr) -> String {
        match &expr.node {
            Node::Switch(value, arms) => {
                let mut w = Writer::new(2);
                w.indent();
                self.switch(pool, *value, arms, &mut w, |generator, id, w| {
                    w.line_fmt(format_args!(
                        "return {};",
                        generator.operand(pool, &pool.nodes[*id])
                    ));
                    false
                });
                w.dedent();
                let body = w.finish();
                if pool.suspends(expr) {
                    format!("(await (async () => {{\n{body}}})())")
                } else {
                    format!("(() => {{\n{body}}})()")
                }
            }
            Node::Closure(c) => self.closure(pool, c, expr.ty),
            Node::WeakRead(id) => format!("({}?.deref() ?? null)", id.name(self.module)),

            Node::FunctionRef(id) => {
                let f = self.module.function(id);
                if let Some(op) = f.meta.intrinsic {
                    let args = (0..f.params.len())
                        .map(|i| format!("arg{i}"))
                        .collect::<Vec<_>>();
                    return format!(
                        "(({}) => {})",
                        args.join(", "),
                        self.operation(op, f.result, "", &args)
                    );
                }
                overloads::function(self.module, f)
            }
            Node::Int(n) => int_literal(expr.ty, *n),
            Node::Float(n) => format!("{n:?}"),
            Node::Bool(b) => b.to_string(),
            Node::Text(s) => quote(s),
            Node::Local(n) => local(&n.name(self.module)),
            Node::Null => "null".into(),
            Node::This => "this".into(),
            Node::Super => "super".into(),
            Node::Coerce(value) => self.expr(pool, &pool.nodes[*value]),
            Node::StaticField { owner, name } => {
                let data = &self.module.types[&self.module.symbols[*owner]];
                let field = data.field(&self.module.symbols[*name]).unwrap();
                if let Some(op) = field.meta.intrinsic {
                    return self.operation(op, data.ty, "", &[]);
                }
                format!(
                    "{}.{}",
                    self.type_name(&data.name.text),
                    member(&field.meta, &field.name.text)
                )
            }
            Node::Field {
                owner,
                receiver,
                name,
            } => {
                let data = &self.module.types[&self.module.symbols[*owner]];
                let field = data.field(&self.module.symbols[*name]).unwrap();
                let input = &pool.nodes[*receiver];
                if let Node::Local(id) = input.node
                    && let Some((_, _, key, value)) = self
                        .entries
                        .iter()
                        .rev()
                        .find(|(name, ty, ..)| *name == id && *ty == input.ty)
                {
                    return if field.name.text == "key" { key } else { value }.clone();
                }
                let recv = self.expr(pool, input);
                if let Some(op) = field.meta.intrinsic {
                    return self.operation(op, pool.nodes[*receiver].ty, &recv, &[]);
                }
                if data.meta.intrinsic == Some(Intrinsic::Collection) {
                    return match field.name.text.as_str() {
                        "size" => format!("__metaReadSize({recv})"),
                        "isEmpty" => format!("__metaReadEmpty({recv})"),
                        _ => unreachable!(),
                    };
                }
                let key = if matches!(input.node, Node::This) && !data.meta.host {
                    self.storage(field)
                } else {
                    member(&field.meta, &field.name.text)
                };
                let value = format!("{recv}.{key}");
                if field.meta.host
                    || data.kind == Kind::Interface
                    || (field.mutable && data.meta.exported && expr.ty.numeric())
                {
                    self.boundary(expr.ty, &value, true)
                } else {
                    value
                }
            }
            Node::Call {
                awaited,
                target,
                receiver,
                args,
                ..
            } => {
                let function = target.function().map(|id| self.module.function(id));
                let recv = receiver.map(|r| self.expr(pool, &pool.nodes[r]));
                let recv_ty = receiver.map(|r| pool.nodes[r].ty).unwrap_or(expr.ty);
                let inputs = &pool.nodes[*args];
                let values = inputs
                    .iter()
                    .map(|arg| {
                        let v = self.expr(pool, arg);
                        if function.is_some_and(|f| f.meta.host) {
                            self.boundary(arg.ty, &v, false)
                        } else {
                            v
                        }
                    })
                    .collect::<Vec<_>>();
                let args = values.join(", ");
                let result = match target {
                    Target::Indirect => format!("(0, {})({args})", recv.unwrap()),
                    Target::Case(index) => {
                        let name = self.module.name(expr.ty);
                        let case = &self.module.types[name].cases[*index];
                        let suffix = if case.fields.is_empty() {
                            String::new()
                        } else {
                            format!("({args})")
                        };
                        format!("{name}.{}{suffix}", case.name.text)
                    }
                    Target::Construct(index) => {
                        let name = self.module.name(expr.ty);
                        let data = &self.module.types[name];
                        if !data.meta.host && data.methods.overloads(INIT).len() > 1 {
                            format!("new {name}(__metaInit_{name}, {index}, [{args}])")
                        } else {
                            format!("new {}({args})", self.type_name(name))
                        }
                    }
                    Target::Copy(indices) => {
                        let name = self.module.name(expr.ty);
                        let updates = indices
                            .iter()
                            .zip(values)
                            .map(|(i, v)| format!("{i}: {v}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        format!(
                            "new {name}(__metaReplace_{name}, {}, {{{updates}}})",
                            recv.unwrap()
                        )
                    }
                    Target::Function(_) | Target::Index(_) => {
                        self.call(function.unwrap(), recv_ty, recv.as_deref(), &values)
                    }
                    Target::SameIdentity => format!("({} === {})", values[0], values[1]),
                    Target::Convert(mode) => convert(
                        inputs[0].ty,
                        self.module.tcx.required(expr.ty),
                        *mode,
                        &values[0],
                    ),
                };
                let result = if *awaited {
                    format!("(await {result})")
                } else {
                    result
                };
                if function.is_some_and(|f| f.meta.host) {
                    self.boundary(expr.ty, &result, true)
                } else {
                    result
                }
            }
            Node::Unary(op, arg) => {
                let inner = self.expr(pool, &pool.nodes[*arg]);
                match op {
                    Unary::Negate => normalize(expr.ty, format!("-({inner})")),
                    Unary::Not => format!("(!{inner})"),
                }
            }
            Node::Binary(op, lhs, rhs) => {
                let l = self.operand(pool, &pool.nodes[*lhs]);
                let r = self.operand(pool, &pool.nodes[*rhs]);
                self.binary(*op, pool.nodes[*lhs].ty, &l, &r)
            }
            Node::Scope(bindings, body) => {
                let args = bindings
                    .iter()
                    .map(|(_, v)| self.expr(pool, &pool.nodes[*v]))
                    .collect::<Vec<_>>()
                    .join(", ");
                let params = bindings
                    .iter()
                    .map(|(n, _)| n.name(self.module))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "(({params}) => {})({args})",
                    self.expr(pool, &pool.nodes[*body])
                )
            }
        }
    }

    fn closure(&mut self, pool: &ExprPool, closure: &Closure, ty: Ty) -> String {
        let TyKind::Function(sig) = self.module.kind(ty) else {
            unreachable!()
        };
        let params = closure
            .params
            .iter()
            .map(|&n| escaped(&self.module.symbols[n]))
            .collect::<Vec<_>>();
        let mut w = Writer::new(2);
        w.open_fmt(format_args!(
            "{}({}) =>",
            async_prefix(sig.is_async),
            params.join(", ")
        ));
        let saved = self.returning.take();
        self.block(&closure.pool, &closure.body, &mut w);
        self.returning = saved;
        w.close();
        let body = w.finish();
        if closure.captures.is_empty() {
            return format!("({})", body.trim_end());
        }
        // Pass snapshots as arguments to a factory. Only the weak handle may
        // enter its lexical environment, never the original strong reference.
        let mut names = Vec::new();
        let mut values = Vec::new();
        for capture in &closure.captures {
            names.push(capture.name.name(self.module));
            let expr = &pool.nodes[capture.value];
            let value = self.expr(pool, expr);
            values.push(if !capture.weak {
                value
            } else if matches!(self.module.kind(expr.ty), TyKind::Optional(_)) {
                format!("(v => v === null ? null : new globalThis.WeakRef(v))({value})")
            } else {
                format!("new globalThis.WeakRef({value})")
            });
        }
        format!(
            "(({}) => {})({})",
            names.join(", "),
            body.trim_end(),
            values.join(", ")
        )
    }

    pub(super) fn binary(&self, op: Binary, ty: Ty, l: &str, r: &str) -> String {
        use Binary::*;
        let token = operator(op);
        match op {
            Mul if matches!(ty, Ty::U32 | Ty::I32) => {
                let product = format!("Math.imul({l}, {r})");
                if ty == Ty::U32 {
                    normalize(ty, product)
                } else {
                    product
                }
            }
            Div | Rem if ty.integer() && !wide(ty) => {
                let name = if op == Div { "Div" } else { "Rem" };
                normalize(ty, format!("__meta{name}({l}, {r})"))
            }
            Add | Sub | Mul | Div | Rem => normalize(ty, format!("{l} {token} {r}")),
            Eq | Ne if matches!(self.module.kind(self.module.tcx.required(ty)), TyKind::Named(n, _) if self.module.types[n].kind == Kind::Data || self.module.types[n].has_payload()) =>
            {
                let eq = self.equality(&ty, "a", "b");
                let not = if op == Ne { "!" } else { "" };
                format!("({not}((a, b) => {eq})({l}, {r}))")
            }
            Eq => format!("({l} === {r})"),
            Ne => format!("({l} !== {r})"),
            Lt | Gt | Le | Ge if ty == Ty::TEXT => format!("(__metaCompare({l}, {r}) {token} 0)"),
            _ => format!("({l} {token} {r})"),
        }
    }

    fn equality(&self, ty: &Ty, lhs: &str, rhs: &str) -> String {
        if let TyKind::Optional(inner) = self.module.kind(*ty) {
            let body = self.equality(&inner, lhs, rhs);
            return format!("({lhs} === null ? {rhs} === null : {rhs} !== null && ({body}))");
        }
        if self.module.intrinsic(*ty).is_some() {
            return format!("{lhs} === {rhs}");
        }
        if let TyKind::Named(n, _) = self.module.kind(*ty)
            && self.module.types[n].has_payload()
        {
            let data = &self.module.types[n];
            let choices = data
                .cases
                .iter()
                .enumerate()
                .map(|(index, case)| {
                    let mut checks = vec![format!("{lhs}.tag === {}", quote(&case.name.text))];
                    for (i, field) in self.module.payload_types(*ty, index).iter().enumerate() {
                        let key = case.key(i);
                        checks.push(self.equality(
                            field,
                            &format!("{lhs}.{key}"),
                            &format!("{rhs}.{key}"),
                        ));
                    }
                    format!("({})", checks.join(" && "))
                })
                .collect::<Vec<_>>()
                .join(" || ");
            return format!("({lhs}.tag === {rhs}.tag && ({choices}))");
        }
        if let TyKind::Named(n, _) = self.module.kind(*ty)
            && self.module.types[n].kind == Kind::Data
        {
            let data = &self.module.types[n];
            let subst = self.module.member_subst(*ty, *ty);
            if let Some(equals) = data.operators.get(&Operator::Equal).and_then(|ops| {
                ops.iter().find(|op| {
                    let f = self.module.function(&op.method);
                    self.module.tcx.substitute(f.params[0].ty, &subst) == *ty
                })
            }) {
                return format!(
                    "{lhs}.{}({rhs})",
                    self.method(self.module.function(&equals.method))
                );
            }
            let fields = &data.fields;
            if fields.is_empty() {
                return "true".into();
            }
            return fields
                .iter()
                .map(|f| {
                    let name = native_name(&f.meta, &f.name.text);
                    let read = |base: &str| {
                        if f.meta.access == Access::Private && !f.meta.host {
                            format!("__metaField${n}${name}({base})")
                        } else {
                            format!("{base}.{name}")
                        }
                    };
                    self.equality(
                        &self.module.tcx.substitute(f.ty, &subst),
                        &read(lhs),
                        &read(rhs),
                    )
                })
                .collect::<Vec<_>>()
                .join(" && ");
        }
        format!("{lhs} === {rhs}")
    }
}

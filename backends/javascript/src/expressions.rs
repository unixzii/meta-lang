use super::*;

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
            .map(|a| self.operand(pool, a))
            .collect::<Vec<_>>()
            .join(", ")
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
            Node::FunctionRef(id) => overloads::function(self.module, self.module.function(id)),
            Node::Int(n) => n.to_string(),
            Node::Float(n) => format!("{n:?}"),
            Node::Bool(b) => b.to_string(),
            Node::Text(s) => quote(s),
            Node::Local(n) => local(&n.name(self.module)),
            Node::Null => "null".into(),
            Node::This => "this".into(),
            Node::Super => "super".into(),
            Node::Coerce(value) => self.expr(pool, &pool.nodes[*value]),
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let field = self.module.types[&self.module.symbols[*owner]]
                    .field(&self.module.symbols[*name])
                    .unwrap();
                format!(
                    "{}.{}",
                    self.operand(pool, &pool.nodes[*receiver]),
                    member(&field.meta, &self.module.symbols[*name])
                )
            }
            Node::Call {
                awaited,
                target,
                receiver,
                args,
                ..
            } => {
                let recv = receiver.as_ref().map(|r| self.expr(pool, &pool.nodes[*r]));
                let args = self.args(pool, &pool.nodes[*args]);
                let call = match target {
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
                        if !data.meta.external && data.methods.overloads(INIT).len() > 1 {
                            format!("new {name}(__metaInit_{name}, {index}, [{args}])")
                        } else {
                            format!("new {}({args})", self.type_name(name))
                        }
                    }
                    Target::Function(id) => {
                        let f = self.module.function(id);
                        if let Some(r) = recv {
                            format!("{r}.{}({args})", self.method(f))
                        } else {
                            format!("{}({args})", overloads::function(self.module, f))
                        }
                    }
                    Target::Builtin(op) => self.builtin(*op, recv.unwrap_or_default(), args),
                };
                if *awaited {
                    format!("(await {call})")
                } else {
                    call
                }
            }
            Node::Unary(op, arg) => {
                let inner = self.expr(pool, &pool.nodes[*arg]);
                match op {
                    Unary::Negate if expr.ty == Ty::I32 => format!("(-({inner}) | 0)"),
                    Unary::Negate => format!("(-({inner}))"),
                    Unary::Not => format!("(!{inner})"),
                }
            }
            Node::Binary(op, lhs, rhs) => {
                let l = self.operand(pool, &pool.nodes[*lhs]);
                let r = self.operand(pool, &pool.nodes[*rhs]);
                self.binary(*op, &pool.nodes[*lhs].ty, &l, &r)
            }
            Node::Scope(bindings, body) => {
                let args = bindings
                    .iter()
                    .map(|(_, v)| self.expr(pool, v))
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
        self.block(&closure.pool, &closure.body, &mut w);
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

    fn binary(&mut self, op: Binary, ty: &Ty, l: &str, r: &str) -> String {
        use Binary::*;
        let token = operator(op);
        match op {
            Add | Sub if *ty == Ty::I32 => format!("(({l} {token} {r}) | 0)"),
            Mul if *ty == Ty::I32 => format!("Math.imul({l}, {r})"),
            Div | Rem if *ty == Ty::I32 => {
                self.features.arithmetic = true;
                let name = if op == Div { "Div" } else { "Rem" };
                format!("__meta{name}({l}, {r})")
            }
            Eq | Ne if matches!(self.module.kind(*ty), TyKind::Named(n, _) if self.module.types[n].kind == Kind::Struct || self.module.types[n].has_payload()) =>
            {
                let eq = self.equality(ty, "a", "b");
                let not = if op == Ne { "!" } else { "" };
                format!("({not}((a, b) => {eq})({l}, {r}))")
            }
            Eq => format!("({l} === {r})"),
            Ne => format!("({l} !== {r})"),
            Lt | Gt | Le | Ge if *ty == Ty::TEXT => {
                self.features.text = true;
                format!("(__metaCompare({l}, {r}) {token} 0)")
            }
            _ => format!("({l} {token} {r})"),
        }
    }

    fn equality(&self, ty: &Ty, lhs: &str, rhs: &str) -> String {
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
            && self.module.types[n].kind == Kind::Struct
        {
            let fields = &self.module.types[n].fields;
            if fields.is_empty() {
                return "true".into();
            }
            return fields
                .iter()
                .map(|f| {
                    let name = native_name(&f.meta, &f.name.text);
                    self.equality(&f.ty, &format!("{lhs}.{name}"), &format!("{rhs}.{name}"))
                })
                .collect::<Vec<_>>()
                .join(" && ");
        }
        format!("{lhs} === {rhs}")
    }

    fn builtin(&mut self, op: Builtin, r: String, args: String) -> String {
        use Builtin::*;
        match op {
            Min => format!("((a, b) => b < a ? b : a)({args})"),
            Max => format!("((a, b) => a <= b ? b : a)({args})"),
            ToFloat => format!("({args})"),
            SameIdentity => format!("((a, b) => a === b)({args})"),
            IsEmpty => format!("({r}.length === 0)"),
            ScalarCount => format!("Array.from({r}).length"),
            Utf8Count => format!("new TextEncoder().encode({r}).length"),
            StartsWith => format!("{r}.startsWith({args})"),
            EndsWith => format!("{r}.endsWith({args})"),
            Contains => format!("{r}.includes({args})"),
            SliceScalars => {
                self.features.text = true;
                format!("__metaSlice({r}, {args})")
            }
        }
    }
}

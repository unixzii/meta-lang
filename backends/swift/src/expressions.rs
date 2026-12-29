use super::*;

fn suspend(call: String, awaited: bool) -> String {
    if awaited {
        format!("(await {call})")
    } else {
        call
    }
}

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

    pub fn arguments(
        &mut self,
        pool: &ExprPool,
        args: &[Expr],
        labels: &[String],
        callee: Option<&Function>,
    ) -> String {
        args.iter()
            .enumerate()
            .map(|(i, expr)| {
                let mut value = self.expr(pool, expr);
                if let Some(mode) = callee.and_then(|f| self.borrows.get(&f.id)?.get(&i)) {
                    if !self.array(expr) {
                        value.push_str(".items");
                    }
                    if *mode == storage::Mode::Write {
                        value.insert(0, '&');
                    }
                }
                labeled(labels.get(i).map_or("_", String::as_str), value)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn expr(&mut self, pool: &ExprPool, expr: &Expr) -> String {
        match &expr.node {
            Node::Switch(value, arms) => {
                let mut w = Writer::new(4);
                w.indent();
                self.switch(pool, *value, arms, false, &mut w, |generator, id, w| {
                    w.line_fmt(format_args!(
                        "return {}",
                        generator.operand(pool, &pool.nodes[*id])
                    ));
                    false
                });
                w.dedent();
                let body = w.finish();
                let ty = self.ty(&expr.ty);
                if pool.suspends(expr) {
                    self.features.async_switch = true;
                    format!("(await __metaSwitch({{ () async -> {ty} in\n{body}}}))")
                } else {
                    format!("({{ () -> {ty} in\n{body}}})()")
                }
            }
            Node::Closure(c) => self.closure(pool, c, expr.ty),
            Node::FunctionRef(id) => {
                let f = self.module.function(id);
                self.reference(f);
                let name = self.function_name(f);
                if !self.callers.contains(id) {
                    return if self.module.functions.overloads(&id.name).len() > 1 {
                        format!("({name} as {})", self.ty(&expr.ty))
                    } else {
                        name
                    };
                }
                // Taking a reference drops default arguments in Swift. Adapt
                // the hidden isolation parameter back to the Meta signature.
                let args = (0..f.params.len())
                    .map(|i| format!("${i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let args = self.isolated_arguments(f, args);
                format!("({{ {name}({args}) }} as {})", self.ty(&expr.ty))
            }
            Node::WeakRead(id) => id.name(self.module).into_owned(),
            Node::Int(n) => format!("{}({n})", self.ty(&expr.ty)),
            Node::Float(n) if expr.ty == Ty::F32 => {
                format!("Swift.Float(bitPattern: 0x{:08x})", (*n as f32).to_bits())
            }
            Node::Float(n) if !n.is_finite() => {
                format!("Double(bitPattern: 0x{:016x})", n.to_bits())
            }
            Node::Float(n) => format!("Double({n:?})"),
            Node::Bool(value) => value.to_string(),
            Node::Text(value) => quote(value),
            Node::Null => format!(
                "(Optional<{}>.none)",
                self.ty(&self.module.tcx.required(expr.ty))
            ),
            Node::Local(n) => ident(&n.name(self.module)),
            Node::This => "self".into(),
            Node::Super => "super".into(),
            Node::Coerce(inner)
                if matches!(
                    self.module.kind(pool.nodes[*inner].ty),
                    TyKind::Param(_) | TyKind::Projection(..)
                ) && matches!(self.module.kind(expr.ty), TyKind::Optional(_)) =>
            {
                self.features.optional = true;
                format!("__metaLift({})", self.expr(pool, &pool.nodes[*inner]))
            }
            Node::Coerce(inner) => self.coerce(pool, &pool.nodes[*inner], &expr.ty),
            Node::StaticField { owner, name } => {
                let data = &self.module.types[&self.module.symbols[*owner]];
                let f = data.field(&self.module.symbols[*name]).unwrap();
                let ty = self.ty(&data.ty);
                if let Some(op) = f.meta.intrinsic {
                    self.operation(op, data.ty, &ty, &[], expr.ty, false)
                } else {
                    self.field(f, &ty)
                }
            }
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let f = self.module.types[&self.module.symbols[*owner]]
                    .field(&self.module.symbols[*name])
                    .unwrap();
                let r = self.operand(pool, &pool.nodes[*receiver]);
                if let Some(op) = f.meta.intrinsic {
                    return self.operation(
                        op,
                        pool.nodes[*receiver].ty,
                        &r,
                        &[],
                        expr.ty,
                        self.array(&pool.nodes[*receiver]),
                    );
                }
                let field = self.field(f, &r);
                let parameters = &self.module.types[&self.module.symbols[*owner]].generics;
                if needs_flatten(
                    self.module,
                    &f.ty,
                    parameters,
                    &self.module.args(pool.nodes[*receiver].ty),
                ) {
                    format!("({field} ?? nil)")
                } else {
                    field
                }
            }
            Node::Call {
                target,
                receiver,
                args,
                types,
                awaited,
                ..
            } => match target {
                Target::Indirect => {
                    let callee = self.expr(pool, &pool.nodes[receiver.unwrap()]);
                    let values = self.arguments(pool, &pool.nodes[*args], &[], None);
                    suspend(format!("({callee})({values})"), *awaited)
                }
                Target::Case(index) => {
                    let case = &self.module.types[self.module.name(expr.ty)].cases[*index];
                    let mut value = format!("{}.{}", self.ty(&expr.ty), ident(&case.name.text));
                    if !case.fields.is_empty() {
                        let args = case
                            .fields
                            .iter()
                            .zip(&pool.nodes[*args])
                            .map(|(field, expr)| {
                                labeled(
                                    field.label.as_deref().unwrap_or("_"),
                                    self.expr(pool, expr),
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        value.push_str(&format!("({args})"));
                    }
                    value
                }
                Target::Construct(index) => {
                    self.construct(pool, &expr.ty, *index, &pool.nodes[*args])
                }
                Target::Function(_) | Target::Index(_) => {
                    let id = target.function().unwrap();
                    let f = self.module.function(id);
                    self.reference(f);
                    let base = receiver.map(|r| &pool.nodes[r]);
                    let r = base.map(|base| self.expr(pool, base)).unwrap_or_default();
                    if let Some(op) = f.meta.intrinsic {
                        let values = pool.nodes[*args]
                            .iter()
                            .map(|arg| self.expr(pool, arg))
                            .collect::<Vec<_>>();
                        return self.operation(
                            op,
                            base.map_or(Ty::UNIT, |b| b.ty),
                            &r,
                            &values,
                            expr.ty,
                            base.is_some_and(|b| self.array(b)),
                        );
                    }
                    let prefix = if r.is_empty() {
                        String::new()
                    } else {
                        format!("{r}.")
                    };
                    if f.meta.getter {
                        return format!("{prefix}{}", self.function_name(f));
                    }
                    let params = self.arguments(pool, &pool.nodes[*args], &self.labels(f), Some(f));
                    let params = self.isolated_arguments(f, params);
                    let call = suspend(
                        format!("{prefix}{}({params})", self.function_name(f)),
                        *awaited,
                    );
                    // Swift preserves Optional<Optional<T>> while Meta has one null.
                    let generics = id
                        .owner
                        .as_ref()
                        .into_iter()
                        .flat_map(|n| self.module.types[n].generics.iter())
                        .chain(&f.generics);
                    let flatten = match self.module.kind(f.result) {
                        TyKind::Optional(inner) => match self.module.kind(inner) {
                            TyKind::Param(name) => {
                                generics.zip(&pool.types[*types]).any(|(n, arg)| {
                                    n == name
                                        && matches!(self.module.kind(*arg), TyKind::Optional(_))
                                })
                            }
                            TyKind::Projection(..) => {
                                let subst = f
                                    .type_params
                                    .iter()
                                    .rev()
                                    .copied()
                                    .zip(pool.types[*types].iter().rev().copied())
                                    .collect();
                                matches!(
                                    self.module.kind(self.module.tcx.substitute(inner, &subst)),
                                    TyKind::Optional(_)
                                )
                            }
                            _ => false,
                        },
                        _ => false,
                    };
                    if flatten {
                        format!("(({call} as Optional<{}>) ?? nil)", self.ty(&expr.ty))
                    } else if !f.generics.is_empty() && f.result != Ty::UNIT {
                        format!("({call} as {})", self.ty(&expr.ty))
                    } else {
                        call
                    }
                }
                Target::SameIdentity => {
                    let values = &pool.nodes[*args];
                    format!(
                        "({} === {})",
                        self.expr(pool, &values[0]),
                        self.expr(pool, &values[1])
                    )
                }
                Target::Convert(how) => {
                    let value = &pool.nodes[*args][0];
                    let arg = self.expr(pool, value);
                    self.convert(*how, value.ty, expr.ty, &arg)
                }
                Target::Copy(slots) => {
                    let base = self.expr(pool, &pool.nodes[receiver.unwrap()]);
                    let args = self.arguments(pool, &pool.nodes[*args], &[], None);
                    self.features
                        .copies
                        .entry(self.module.name(expr.ty).to_owned())
                        .or_default()
                        .insert(slots.clone());
                    format!("{base}.{}({args})", support::copy_name(slots))
                }
            },
            Node::Unary(op, inner) => {
                let inner = self.expr(pool, &pool.nodes[*inner]);
                match op {
                    Unary::Negate => self.negate(expr.ty, &inner),
                    Unary::Not => format!("(!{inner})"),
                }
            }
            Node::Binary(op @ (Binary::Eq | Binary::Ne), lhs, rhs)
                if matches!(pool.nodes[*lhs].node, Node::Null)
                    || matches!(pool.nodes[*rhs].node, Node::Null) =>
            {
                // A typed nil-to-optional comparison would require Wrapped:
                // Equatable. Swift's nil literal pattern works for every T.
                let value = if matches!(pool.nodes[*lhs].node, Node::Null) {
                    rhs
                } else {
                    lhs
                };
                format!(
                    "({} {} nil)",
                    self.expr(pool, &pool.nodes[*value]),
                    operator(*op)
                )
            }
            Node::Binary(op, lhs, rhs) => {
                let l = self.operand(pool, &pool.nodes[*lhs]);
                let r = self.operand(pool, &pool.nodes[*rhs]);
                // Swift's lazy operators use synchronous autoclosures. Keep
                // suspension inside the selected branch, including inline scopes.
                if matches!(op, Binary::And | Binary::Or | Binary::Coalesce)
                    && pool.suspends(&pool.nodes[*rhs])
                {
                    return match op {
                        Binary::And => format!("({l} ? {r} : false)"),
                        Binary::Or => format!("({l} ? true : {r})"),
                        Binary::Coalesce => {
                            self.features.async_coalesce = true;
                            format!("(await __metaCoalesce({l}, {{ {r} }}))")
                        }
                        _ => unreachable!(),
                    };
                }
                self.binary(*op, &pool.nodes[*lhs].ty, &l, &r)
            }
            Node::Scope(bindings, body) => {
                // A nonescaping closure keeps temporaries within lazy operands.
                let params = bindings
                    .iter()
                    .map(|(name, arg)| {
                        format!(
                            "{}: {}",
                            name.name(self.module),
                            self.parameter_type(&pool.nodes[*arg].ty)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let args = bindings
                    .iter()
                    .map(|(_, arg)| self.expr(pool, &pool.nodes[*arg]))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "({{ ({params}) -> {} in {} }})({args})",
                    self.ty(&expr.ty),
                    self.expr(pool, &pool.nodes[*body])
                )
            }
        }
    }

    pub(super) fn isolated_arguments(&self, f: &Function, args: String) -> String {
        if !self.callers.contains(&f.id) {
            return args;
        }
        let actor = if self.forwards_isolation {
            "__metaIsolation"
        } else {
            "#isolation"
        };
        let separator = if args.is_empty() { "" } else { ", " };
        if f.meta.host {
            format!("isolation: {actor}{separator}{args}")
        } else {
            format!("{args}{separator}__metaIsolation: {actor}")
        }
    }

    fn closure(&mut self, pool: &ExprPool, closure: &Closure, ty: Ty) -> String {
        let TyKind::Function(sig) = self.module.kind(ty) else {
            unreachable!()
        };
        let mut captures = String::new();
        if !closure.captures.is_empty() {
            let items = closure
                .captures
                .iter()
                .map(|c| {
                    let prefix = if c.weak { "weak " } else { "" };
                    let value = self.expr(pool, &pool.nodes[c.value]);
                    format!("{prefix}{} = {value}", c.name.name(self.module))
                })
                .collect::<Vec<_>>();
            captures = format!("[{}] ", items.join(", "));
        }
        let params = closure
            .params
            .iter()
            .zip(sig.params())
            .map(|(&name, ty)| {
                format!(
                    "{}: {}",
                    escaped(&self.module.symbols[name]),
                    self.parameter_type(ty)
                )
            })
            .collect::<Vec<_>>();
        let mut w = Writer::new(4);
        self.features.async_types |= sig.is_async;
        let effect = if sig.is_async { " async" } else { "" };
        w.line_fmt(format_args!(
            "{{ {captures}({}){effect} -> {} in",
            params.join(", "),
            self.ty(&sig.result())
        ));
        w.indent();
        let outer = self.forwards_isolation;
        self.forwards_isolation &= !sig.is_async;
        self.block(&closure.pool, &closure.body, &mut w);
        self.forwards_isolation = outer;
        w.close();
        w.finish().trim_end().to_owned()
    }

    fn coerce(&mut self, pool: &ExprPool, inner: &Expr, to: &Ty) -> String {
        let value = self.expr(pool, inner);
        format!("({value} as {})", self.ty(to))
    }

    pub(super) fn field(&mut self, field: &Field, receiver: &str) -> String {
        let path = native_name(&field.meta, &field.name.text);
        let read = format!("{receiver}.{}", escaped(path));
        if let Some(attr) = &field.meta.native
            && option(attr, "as").is_some()
        {
            format!("{}({read})", self.ty(&field.ty))
        } else {
            read
        }
    }

    fn construct(&mut self, pool: &ExprPool, ty: &Ty, index: usize, args: &[Expr]) -> String {
        let data = &self.module.types[self.module.name(*ty)];
        use std::fmt::Write;
        let labels = data
            .methods
            .overloads(INIT)
            .get(index)
            .map(|f| self.labels(f));
        let mut result = String::with_capacity(32 + args.len() * 20);
        write!(result, "{}(", self.ty(ty)).unwrap();
        for (i, arg) in args.iter().enumerate() {
            if i != 0 {
                result.push_str(", ");
            }
            let label = labels
                .as_ref()
                .map_or_else(|| data.fields[i].name.text.as_str(), |names| &names[i]);
            if label != "_" {
                write!(result, "{}: ", escaped(label)).unwrap();
            }
            let value = self.operand(pool, arg);
            if let Some(field) = data.field(label)
                && let Some(attr) = &field.meta.native
                && let Some(native) = option(attr, "as")
            {
                write!(result, "{native}({value})").unwrap();
            } else {
                result.push_str(&value);
            }
        }
        result.push(')');
        result
    }

    pub(super) fn binary(&mut self, op: Binary, ty: &Ty, l: &str, r: &str) -> String {
        use Binary::*;
        let token = operator(op);
        match op {
            Add | Sub | Mul if ty.integer() => format!("({l} &{token} {r})"),
            Div | Rem if ty.integer() => {
                self.features.arithmetic = true;
                let name = if op == Div { "Div" } else { "Rem" };
                format!("__meta{name}({l}, {r})")
            }
            Eq | Ne
                if matches!(self.module.kind(*ty), TyKind::Named(n, _) if (self.module.types[n].kind == Kind::Data && self.module.types[n].meta.intrinsic.is_none()) || self.module.types[n].has_payload())
                    || matches!(self.module.kind(*ty), TyKind::Optional(_)) =>
            {
                let t = self.ty(ty);
                let eq = self.equality(ty, "a", "b");
                let not = if op == Ne { "!" } else { "" };
                format!("({not}({{ (a: {t}, b: {t}) in {eq} }})({l}, {r}))")
            }
            Eq | Ne if *ty == Ty::TEXT => {
                let not = if op == Ne { "!" } else { "" };
                format!("({not}{l}.utf8.elementsEqual({r}.utf8))")
            }
            Lt | Gt | Le | Ge if *ty == Ty::TEXT => {
                // Keep evaluation left-to-right even when reversing the comparison.
                let test = match op {
                    Lt => "a.utf8.lexicographicallyPrecedes(b.utf8)",
                    Gt => "b.utf8.lexicographicallyPrecedes(a.utf8)",
                    Le => "!b.utf8.lexicographicallyPrecedes(a.utf8)",
                    _ => "!a.utf8.lexicographicallyPrecedes(b.utf8)",
                };
                format!("({{ (a: String, b: String) in {test} }})({l}, {r})")
            }
            _ => format!("({l} {token} {r})"),
        }
    }

    fn equality(&mut self, ty: &Ty, lhs: &str, rhs: &str) -> String {
        if let Some(data) = self.module.nominal(*ty)
            && let Some(bindings) = data.operators.get(&Operator::Equal)
            && let Some(f) = bindings
                .iter()
                .map(|entry| self.module.function(&entry.method))
                .find(|f| f.meta.intrinsic.is_none() && f.params[0].ty == data.ty)
        {
            // Structural comparisons are synthesized after inline expansion.
            // A nested custom operator still needs a callable implementation.
            if f.inline && !f.emitted() {
                self.features.helpers.insert(f.id.clone());
            }
            let arg = labeled(&self.labels(f)[0], rhs.to_owned());
            return format!("{lhs}.{}({arg})", self.function_name(f));
        }
        if let TyKind::Optional(inner) = self.module.kind(*ty) {
            let test = self.equality(&inner, "a", "b");
            return format!(
                "({{ () -> Bool in switch ({lhs}, {rhs}) {{ case let (.some(a), .some(b)): return {test}; case (.none, .none): return true; default: return false }} }})()"
            );
        }
        if let TyKind::Named(n, _) = self.module.kind(*ty)
            && self.module.types[n].has_payload()
        {
            let data = &self.module.types[n];
            // Synthesized Equatable would use Swift's normalized String equality.
            let mut out = Writer::new(4);
            out.open_fmt(format_args!("switch ({lhs}, {rhs})"));
            for (index, case) in data.cases.iter().enumerate() {
                let pattern = |prefix: &str| {
                    let name = ident(&case.name.text);
                    if case.fields.is_empty() {
                        return format!(".{name}");
                    }
                    let fields = case
                        .fields
                        .iter()
                        .enumerate()
                        .map(|(i, f)| {
                            labeled(
                                f.label.as_deref().unwrap_or("_"),
                                format!("let {prefix}{i}"),
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(".{name}({fields})")
                };
                let mut checks = Vec::new();
                for (i, field) in self.module.payload_types(*ty, index).iter().enumerate() {
                    checks.push(self.stored_equality(
                        *ty,
                        case.fields[i].ty,
                        *field,
                        format!("l{i}"),
                        format!("r{i}"),
                    ));
                }
                let check = if checks.is_empty() {
                    "true".into()
                } else {
                    checks.join(" && ")
                };
                out.line_fmt(format_args!(
                    "case ({}, {}): return {check}",
                    pattern("l"),
                    pattern("r")
                ));
            }
            if data.cases.len() > 1 {
                out.line("default: return false");
            }
            out.close();
            return format!("({{ () -> Bool in\n{}}})()", out.finish());
        }
        if let TyKind::Named(n, _) = self.module.kind(*ty)
            && self.module.types[n].kind == Kind::Data
            && self.module.types[n].meta.intrinsic.is_none()
        {
            let subst = self.module.member_subst(*ty, *ty);
            let fields = &self.module.types[n].fields;
            if fields.is_empty() {
                return "true".into();
            }
            return fields
                .iter()
                .map(|f| {
                    let l = self.field(f, lhs);
                    let r = self.field(f, rhs);
                    self.stored_equality(*ty, f.ty, self.module.tcx.substitute(f.ty, &subst), l, r)
                })
                .collect::<Vec<_>>()
                .join(" && ");
        }
        if *ty == Ty::TEXT {
            format!("{lhs}.utf8.elementsEqual({rhs}.utf8)")
        } else {
            format!("{lhs} == {rhs}")
        }
    }

    // An Optional<T> field specialized with T = String? has two Swift
    // layers. Compare its single Meta projection just as a field read would.
    fn stored_equality(
        &mut self,
        owner: Ty,
        declared: Ty,
        actual: Ty,
        l: String,
        r: String,
    ) -> String {
        let data = &self.module.types[self.module.name(owner)];
        if needs_flatten(
            self.module,
            &declared,
            &data.generics,
            &self.module.args(owner),
        ) {
            self.equality(&actual, &format!("({l} ?? nil)"), &format!("({r} ?? nil)"))
        } else {
            self.equality(&actual, &l, &r)
        }
    }
}

pub(super) fn needs_flatten(
    module: &Module,
    result: &Ty,
    names: &[String],
    arguments: &[Ty],
) -> bool {
    let TyKind::Optional(inner) = module.kind(*result) else {
        return false;
    };
    let TyKind::Param(name) = module.kind(inner) else {
        return false;
    };
    names
        .iter()
        .zip(arguments)
        .any(|(n, arg)| n == name && matches!(module.kind(*arg), TyKind::Optional(_)))
}

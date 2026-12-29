//! Expand writable subscripts at the point where the access takes place.
use super::*;

#[derive(Default)]
pub(super) struct Writeback {
    bindings: Vec<(String, String)>,
    stores: Vec<String>,
}

impl Writeback {
    pub(super) fn bind(&mut self, js: &mut Generator<'_>, value: String) -> String {
        // The previous getter already saved the base of a nested access.
        if self.bindings.last().is_some_and(|(name, _)| name == &value) {
            return value;
        }
        let name = js.temp();
        self.bindings.push((name.clone(), value));
        name
    }

    // A statement can use ordinary locals. Save a call's result before
    // restoring its arguments, then let the enclosing statement consume it.
    pub(super) fn emit(
        self,
        w: &mut Writer,
        operation: &str,
        result: Option<&str>,
        suspends: bool,
    ) {
        for (name, value) in self.bindings {
            w.line(format!("let {name} = {value};"));
        }
        let protect = suspends && !self.stores.is_empty();
        if protect {
            if let Some(name) = result {
                w.line(format!("let {name};"));
            }
            w.open("try");
        }
        if let Some(name) = result {
            let declaration = if protect { "" } else { "const " };
            w.line(format!("{declaration}{name} = {operation};"));
        } else {
            w.line(format!("{operation};"));
        }
        if protect {
            w.branch("finally");
        }
        for store in self.stores.into_iter().rev() {
            w.line(format!("{store};"));
        }
        if protect {
            w.close();
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    // A nested expression may sit behind &&, || or ??, or run on every
    // loop test. Only declarations can move outside its evaluation point.
    pub(super) fn expression(
        self,
        js: &mut Generator<'_>,
        operation: String,
        suspends: bool,
    ) -> String {
        if suspends && !self.stores.is_empty() {
            // An awaited rejection must also finish the pending writes.
            let result = js.temp();
            let mut w = Writer::new(2);
            w.open("(await (async () =>");
            self.emit(&mut w, &operation, Some(&result), true);
            w.line(format!("return {result};"));
            w.dedent();
            w.line("})())");
            return w.finish().trim_end().to_owned();
        }
        let mut parts = Vec::new();
        for (name, value) in self.bindings {
            parts.push(format!("{name} = {value}"));
            js.temps.push(name);
        }
        if self.stores.is_empty() {
            parts.push(operation);
        } else {
            let result = js.temp();
            parts.push(format!("{result} = {operation}"));
            parts.extend(self.stores.into_iter().rev());
            parts.push(result.clone());
            js.temps.push(result);
        }
        format!("({})", parts.join(", "))
    }
}

impl Generator<'_> {
    // Each closure and switch arm can introduce nested expressions while
    // lowering the surrounding statement. Drain only this scope's names.
    pub(super) fn scoped<T>(&mut self, w: &mut Writer, lower: impl FnOnce(&mut Self) -> T) -> T {
        let start = self.temps.len();
        let result = lower(self);
        if start < self.temps.len() {
            w.line(format!("let {};", self.temps[start..].join(", ")));
            self.temps.truncate(start);
        }
        result
    }

    fn index_place(
        &mut self,
        pool: &ExprPool,
        expr: &Expr,
        plan: &mut Writeback,
        inout: bool,
    ) -> String {
        let Node::Call {
            target: Target::Index(pair),
            receiver: Some(base),
            args,
            ..
        } = &expr.node
        else {
            unreachable!("writable subscript")
        };
        let setter = self.module.function(&pair.set);
        let base = if setter.mutating {
            self.mutable_place(pool, &pool.nodes[*base], plan)
        } else {
            self.expr(pool, &pool.nodes[*base])
        };
        let base = plan.bind(self, base);
        let index = &pool.nodes[*args][0];
        let key = self.value(pool, index);
        let key = if matches!(index.node, Node::Int(_) | Node::Bool(_)) {
            key
        } else {
            plan.bind(self, key)
        };
        let get = self.method(self.module.function(&pair.get));
        let set = self.method(setter);
        let value = self.copy(expr.ty, format!("{base}.{get}({key})"));
        // Only a true inout argument needs the writable cell ABI.
        let value = if inout {
            format!("{{ value: {value} }}")
        } else {
            value
        };
        let name = plan.bind(self, value);
        let suffix = if inout { ".value" } else { "" };
        plan.stores
            .push(format!("{base}.{set}({key}, {name}{suffix})"));
        name
    }

    pub(super) fn mutable_place(
        &mut self,
        pool: &ExprPool,
        expr: &Expr,
        plan: &mut Writeback,
    ) -> String {
        match &expr.node {
            Node::Field { .. } => self.field_place(pool, expr, plan, false),
            Node::Call {
                target: Target::Index(_),
                ..
            } => self.index_place(pool, expr, plan, false),
            _ => self.operand(pool, expr).into_owned(),
        }
    }

    pub(super) fn field_place(
        &mut self,
        pool: &ExprPool,
        expr: &Expr,
        plan: &mut Writeback,
        capture: bool,
    ) -> String {
        let Node::Field {
            receiver,
            owner,
            name,
        } = expr.node
        else {
            unreachable!("field place")
        };
        let data = &self.module.types[&self.module.symbols[owner]];
        let field = data.field(&self.module.symbols[name]).unwrap();
        let receiver = &pool.nodes[receiver];
        let mut base = if data.kind == Kind::Class {
            self.expr(pool, receiver)
        } else {
            self.mutable_place(pool, receiver, plan)
        };
        if capture {
            base = plan.bind(self, base);
        }
        format!("{base}.{}", member(&field.meta, &field.name.text))
    }

    pub(super) fn address(&mut self, pool: &ExprPool, expr: &Expr, plan: &mut Writeback) -> String {
        let location = match &expr.node {
            Node::Local(LocalId::Inout(n)) => return local(&self.module.symbols[*n]),
            Node::Local(id) => local(&id.name(self.module)),
            Node::Field { .. } => self.field_place(pool, expr, plan, true),
            Node::Call {
                target: Target::Index(_),
                ..
            } => return self.index_place(pool, expr, plan, true),
            _ => unreachable!("validated inout argument"),
        };
        format!(
            "{{ get value() {{ return {location}; }}, set value(__metaValue) {{ {location} = __metaValue; }} }}"
        )
    }
}

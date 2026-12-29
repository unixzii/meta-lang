use super::*;

fn params(f: &Function) -> String {
    f.params
        .iter()
        .map(|p| escaped(&p.name.text))
        .collect::<Vec<_>>()
        .join(", ")
}

impl<'a> Generator<'a> {
    pub fn emit(&mut self) -> String {
        let mut w = Writer::new(2);
        for data in self
            .module
            .types
            .values()
            .filter(|d| !d.meta.host && d.meta.intrinsic.is_none() && d.kind != Kind::Interface)
        {
            let prefix = export(&data.meta);
            let name = &data.name.text;
            if data.kind == Kind::Enum {
                let tagged = data.has_payload();
                let cases = data
                    .cases
                    .iter()
                    .map(|case| {
                        let key = quote(&case.name.text);
                        if !tagged {
                            return format!("[{key}]: {key}");
                        }
                        let mut params = Vec::new();
                        let mut fields = vec![format!("tag: {key}")];
                        for (i, field) in case.fields.iter().enumerate() {
                            let arg = format!("arg{i}");
                            let value = if data.meta.exported {
                                self.boundary(field.ty, &arg, true)
                            } else {
                                arg.clone()
                            };
                            params.push(arg);
                            fields.push(format!("[{}]: {value}", quote(&case.key(i))));
                        }
                        let value = format!("Object.freeze({{ {} }})", fields.join(", "));
                        if params.is_empty() {
                            format!("[{key}]: {value}")
                        } else {
                            format!("[{key}]({}) {{ return {value}; }}", params.join(", "))
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                w.line_fmt(format_args!(
                    "{prefix}const {name} = Object.freeze({{ {cases} }});"
                ));
                w.blank();
                continue;
            }
            let base = data
                .base
                .as_ref()
                .map(|b| format!(" extends {}", self.type_name(b)))
                .unwrap_or_default();
            let inits = data.methods.overloads(INIT);
            if inits.len() > 1 {
                w.line(format!("const __metaInit_{name} = Symbol();"));
            }
            if data.kind == Kind::Data
                && (self.usage.copies.contains(name) || !data.type_params.is_empty())
            {
                w.line(format!("const __metaReplace_{name} = Symbol();"));
            }
            let private_fields = || {
                data.fields
                    .iter()
                    .filter(|f| data.kind == Kind::Data && f.meta.access == Access::Private)
            };
            for field in private_fields() {
                w.line(format!("let __metaField${name}${};", field.name.text));
            }
            w.open_fmt(format_args!("{prefix}class {name}{base}"));
            // Synthesized equality outside the class must still read private fields.
            for field in private_fields() {
                let key = &field.name.text;
                w.line(format!(
                    "static {{ __metaField${name}${key} = value => value.#{key}; }}"
                ));
            }
            for field in &data.fields {
                let key = member(&field.meta, &field.name.text);
                if self.protect(field) {
                    let slot = format!("#__metaField_{key}");
                    let read = self.boundary(field.ty, &format!("this.{slot}"), false);
                    w.line(format!("{slot};"));
                    w.line(format!("get {key}() {{ return {read}; }}"));
                    if field.mutable {
                        let value = self.boundary(field.ty, "value", true);
                        w.line(format!("set {key}(value) {{ this.{slot} = {value}; }}"));
                    }
                } else {
                    w.line(format!("{key};"));
                }
            }
            if inits.len() > 1 {
                self.constructors(data, inits, &mut w);
            } else if data.kind == Kind::Data && inits.is_empty() {
                let params = data
                    .fields
                    .iter()
                    .map(|p| local(&p.name.text))
                    .collect::<Vec<_>>()
                    .join(", ");
                w.open_fmt(format_args!("constructor({params})"));
                self.replacement(data, &mut w);
                for field in &data.fields {
                    let value = local(&field.name.text);
                    let value = if data.meta.exported {
                        self.boundary(field.ty, &value, true)
                    } else {
                        value
                    };
                    w.line(format!("this.{} = {value};", self.storage(field)));
                }
                w.line("Object.freeze(this);");
                w.close();
            } else {
                let init = data.constructor();
                w.open(format!(
                    "constructor({})",
                    init.map(params).unwrap_or_default()
                ));
                self.replacement(data, &mut w);
                self.initialize(data, init, &mut w);
                w.close();
            }
            self.factories(data, inits, &mut w);
            for f in data.methods.values().filter(|f| {
                !f.is_init()
                    && (f.emitted() || (f.inline && f.meta.operator == Some(Operator::Equal)))
            }) {
                w.blank();
                w.open_fmt(format_args!(
                    "{}{}({})",
                    if f.meta.getter {
                        "get "
                    } else {
                        async_prefix(f.is_async)
                    },
                    self.method(f),
                    params(f)
                ));
                self.function_body(f, &mut w);
                w.close();
                for slot in self.dispatch.bridges(f) {
                    let method = self.method(f);
                    w.line(format!(
                        "{slot}(...args) {{ return this.{method}(...args); }}"
                    ));
                }
            }
            self.wrappers(&data.methods, &mut w);
            w.close();
            w.blank();
        }
        for data in self
            .module
            .types
            .values()
            .filter(|d| d.meta.host || d.meta.intrinsic.is_some())
        {
            for f in data.methods.values() {
                if !self.usage.helper(f) || f.is_init() {
                    continue;
                }
                w.open(format!(
                    "{}function {}({})",
                    async_prefix(f.is_async),
                    operations::helper_name(f),
                    params(f)
                ));
                // Private helpers are called exclusively with typed Meta values.
                self.block(&f.pool, &f.body, &mut w);
                w.close();
            }
        }
        for f in self.module.functions.values().filter(|f| f.emitted()) {
            if f.meta.trusted && !f.meta.exported && !self.usage.helper(f) {
                continue;
            }
            w.open_fmt(format_args!(
                "{}{}function {}({})",
                if overloads::overloaded(self.module, f) {
                    ""
                } else {
                    export(&f.meta)
                },
                async_prefix(f.is_async),
                if overloads::overloaded(self.module, f) {
                    overloads::internal(f)
                } else {
                    self.dispatch.name(f).to_owned()
                },
                params(f)
            ));
            self.function_body(f, &mut w);
            w.close();
            w.blank();
        }
        self.wrappers(&self.module.functions, &mut w);
        self.projectors(&mut w);
        w.finish()
    }

    fn protect(&self, field: &Field) -> bool {
        field.meta.exported
            && field.meta.access != Access::Private
            && self.boundary(field.ty, "v", false) != "v"
    }

    pub(super) fn storage(&self, field: &Field) -> String {
        if self.protect(field) {
            format!("#__metaField_{}", field.name.text)
        } else {
            member(&field.meta, &field.name.text)
        }
    }

    fn function_body(&mut self, f: &Function, w: &mut Writer) {
        self.check_params(f, w);
        self.returning = f.meta.exported.then_some(f.result);
        self.block(&f.pool, &f.body, w);
        self.returning = None;
    }

    // A replacement is already typed. Bypass user initializers, including
    // their side effects, and share every field omitted at the call site.
    fn replacement(&self, data: &Nominal, w: &mut Writer) {
        if data.kind != Kind::Data
            || (!self.usage.copies.contains(&data.name.text) && data.type_params.is_empty())
        {
            return;
        }
        w.open(format!(
            "if (arguments[0] === __metaReplace_{})",
            data.name.text
        ));
        for (i, field) in data.fields.iter().enumerate() {
            let key = self.storage(field);
            w.line(format!("this.{key} = Object.hasOwn(arguments[2], {i}) ? arguments[2][{i}] : arguments[1].{key};"));
        }
        w.line("return Object.freeze(this);");
        w.close();
    }

    fn initialize(&mut self, data: &Nominal, init: Option<&Function>, w: &mut Writer) {
        let plan = &data.initializers[init.map_or(0, |f| f.id.index)];
        if let Some(f) = init {
            self.check_params(f, w);
        }
        if let Some((_, args)) = &plan.super_call {
            let args = self.args(&plan.pool, args);
            w.line(format!("super({args});"));
        }
        for (field, expr) in data.fields.iter().zip(&plan.fields) {
            let value = self.expr(&plan.pool, expr);
            w.line(format!("this.{} = {value};", self.storage(field)));
        }
        if let Some(f) = init {
            self.block(&f.pool, &f.body, w);
        }
        if data.kind == Kind::Data {
            w.line("Object.freeze(this);");
        }
    }

    // Internal calls carry a module-private symbol, the statically resolved
    // initializer index and the evaluated arguments. Host calls enter by shape.
    fn constructors(&mut self, data: &Nominal, inits: &[Function], w: &mut Writer) {
        let name = &data.name.text;
        w.open("constructor(...__metaArgs)");
        self.replacement(data, w);
        w.line("let __metaInitializer = -1;");
        w.open(format!("if (__metaArgs[0] === __metaInit_{name})"));
        w.line("__metaInitializer = __metaArgs[1];");
        w.line("__metaArgs = __metaArgs[2];");
        w.close();
        for f in inits
            .iter()
            .filter(|f| f.meta.exported && f.meta.js_name.is_none())
        {
            w.line(format!(
                "else if ({}) __metaInitializer = {};",
                overloads::guard(self.module, f),
                f.id.index
            ));
        }
        for f in inits {
            w.open(format!("if (__metaInitializer === {})", f.id.index));
            if !f.params.is_empty() {
                w.line(format!("let [{}] = __metaArgs;", params(f)));
            }
            self.initialize(data, Some(f), w);
            w.line("return;");
            w.close();
        }
        w.line(format!(
            "throw new TypeError(\"No matching initializer for {name}\");"
        ));
        w.close();
    }

    fn factories(&self, data: &Nominal, inits: &[Function], w: &mut Writer) {
        let name = &data.name.text;
        for (entry, group) in self.dispatch.groups(inits) {
            if entry == INIT {
                continue;
            }
            w.open(format!("static {entry}(...__metaArgs)"));
            if inits.len() == 1 {
                w.line(format!("return new {name}(...__metaArgs);"));
            } else {
                for f in group {
                    w.line(format!(
                        "if ({}) return new {name}(__metaInit_{name}, {}, __metaArgs);",
                        overloads::guard(self.module, f),
                        f.id.index
                    ));
                }
                w.line(format!(
                    "throw new TypeError(\"No matching initializer for {entry}\");"
                ));
            }
            w.close();
        }
    }

    fn pattern(
        &self,
        pool: &ExprPool,
        pattern: &Pattern,
        value: &str,
        tests: &mut Vec<String>,
        bindings: &mut Vec<String>,
    ) {
        match &pattern.kind {
            PatternKind::Any => {}
            PatternKind::Bind(id) => {
                bindings.push(format!("const {} = {value};", local(&id.name(self.module))))
            }
            PatternKind::Test(Test::Present, children) => {
                tests.push(format!("{value} !== null"));
                self.pattern(pool, &pool.patterns[*children][0], value, tests, bindings);
            }
            PatternKind::Test(Test::Null, _) => tests.push(format!("{value} === null")),
            PatternKind::Test(Test::Bool(b), _) => tests.push(format!("{value} === {b}")),
            PatternKind::Test(Test::Int(n), _) => tests.push(format!(
                "{value} === {}",
                operations::int_literal(pattern.ty, *n)
            )),
            PatternKind::Test(Test::Text(s), _) => tests.push(format!("{value} === {}", quote(s))),
            PatternKind::Test(Test::Case(index), children) => {
                let data = &self.module.types[self.module.name(pattern.ty)];
                let case = &data.cases[*index];
                let tag = if data.has_payload() { ".tag" } else { "" };
                tests.push(format!("{value}{tag} === {}", quote(&case.name.text)));
                for (i, child) in pool.patterns[*children].iter().enumerate() {
                    self.pattern(
                        pool,
                        child,
                        &format!("{value}.{}", case.key(i)),
                        tests,
                        bindings,
                    );
                }
            }
        }
    }

    pub(super) fn switch<B>(
        &mut self,
        pool: &ExprPool,
        value: ExprId,
        arms: &[Arm<B>],
        w: &mut Writer,
        emit: impl Fn(&mut Self, &B, &mut Writer) -> bool,
    ) {
        // A labeled block leaves continue targeting the enclosing loop.
        let tmp = self.temp();
        let done = self.temp();
        w.open(format!("{done}:"));
        let subject = self.expr(pool, &pool.nodes[value]);
        w.line_fmt(format_args!("const {tmp} = {subject};"));
        for arm in arms {
            let mut tests = Vec::new();
            let mut bindings = Vec::new();
            self.pattern(
                pool,
                &pool.patterns[arm.pattern],
                &tmp,
                &mut tests,
                &mut bindings,
            );
            let condition = if tests.is_empty() {
                String::new()
            } else {
                format!("if ({})", tests.join(" && "))
            };
            w.open(condition);
            for binding in bindings {
                w.line(binding);
            }
            if let Some(guard) = arm.guard {
                let test = self.expr(pool, &pool.nodes[guard]);
                w.open_fmt(format_args!("if ({test})"));
            }
            if emit(self, &arm.body, w) {
                w.line_fmt(format_args!("break {done};"));
            }
            if arm.guard.is_some() {
                w.close();
            }
            w.close();
        }
        w.close();
    }

    pub(super) fn block(&mut self, pool: &ExprPool, block: &Block, w: &mut Writer) {
        for stmt in block {
            match stmt {
                Stmt::Local {
                    name,
                    mutable,
                    value,
                    ..
                } => {
                    let keyword = if *mutable { "let" } else { "const" };
                    let value = self.expr(pool, &pool.nodes[*value]);
                    w.line_fmt(format_args!(
                        "{keyword} {} = {value};",
                        escaped(&name.name(self.module))
                    ));
                }
                Stmt::Assign { target, op, value } => {
                    self.assignment(pool, &pool.nodes[*target], *op, &pool.nodes[*value], w);
                }
                Stmt::Expr(expr) => {
                    w.line(format!("{};", self.expr(pool, &pool.nodes[*expr])));
                }
                Stmt::Return(None) => w.line("return;"),
                Stmt::Return(Some(value)) => {
                    let result = &pool.nodes[*value];
                    let value = self.expr(pool, result);
                    let value = if let Some(ty) = self.returning
                        && !self.fresh_snapshot(result)
                    {
                        self.boundary(ty, &value, false)
                    } else {
                        value
                    };
                    w.line_fmt(format_args!("return {value};"));
                }
                Stmt::If {
                    binding,
                    condition,
                    yes,
                    no,
                } => {
                    let expr = self.expr(pool, &pool.nodes[*condition]);
                    if let Some(n) = binding {
                        let tmp = self.temp();
                        w.line_fmt(format_args!("const {tmp} = {expr};"));
                        w.open_fmt(format_args!("if ({tmp} !== null)"));
                        w.line_fmt(format_args!("const {} = {tmp};", local(n)));
                    } else {
                        w.open_fmt(format_args!("if ({expr})"));
                    }
                    self.block(pool, yes, w);
                    if !no.is_empty() {
                        w.branch("else");
                        self.block(pool, no, w);
                    }
                    w.close();
                }
                Stmt::While(expr, body) => {
                    let test = self.operand(pool, &pool.nodes[*expr]);
                    w.open_fmt(format_args!("while ({test})"));
                    self.block(pool, body, w);
                    w.close();
                }
                Stmt::ForEach {
                    source,
                    plan,
                    name,
                    body,
                    element,
                } => {
                    let source_value = self.expr(pool, &pool.nodes[*source]);
                    let src = self.temp();
                    w.line(format!("const {src} = {source_value};"));
                    let binding = local(&name.name(self.module));
                    let depth = self.entries.len();
                    match plan {
                        Iteration::Intrinsic(Intrinsic::Text) => {
                            let text = self.temp();
                            w.open(format!("for (const {text} of {src})"));
                            w.line(format!("const {binding} = {text}.codePointAt(0);"));
                        }
                        Iteration::Intrinsic(Intrinsic::Map | Intrinsic::MutableMap) => {
                            let key = self.temp();
                            let value = self.temp();
                            w.open(format!("for (const [{key}, {value}] of {src})"));
                            let mut value = value;
                            let ty = self.module.args(*element)[1];
                            if matches!(plan, Iteration::Intrinsic(Intrinsic::MutableMap))
                                && (self.snapshot(ty) || ty == Ty::F32)
                            {
                                let item = self.boundary(ty, &value, true);
                                value = self.temp();
                                w.line(format!("const {value} = {item};"));
                            }
                            if fields_only(pool, *name, *element) {
                                self.entries.push((*name, *element, key, value));
                            } else {
                                w.line(format!("const {binding} = new MapEntry({key}, {value});"));
                            }
                        }
                        Iteration::Intrinsic(Intrinsic::MutableList | Intrinsic::MutableSet)
                            if self.snapshot(*element) || *element == Ty::F32 =>
                        {
                            let item = self.temp();
                            w.open(format!("for (const {item} of {src})"));
                            w.line(format!(
                                "const {binding} = {};",
                                self.boundary(*element, &item, true)
                            ));
                        }
                        Iteration::Intrinsic(_) => {
                            w.open(format!("for (const {binding} of {src})"))
                        }
                        Iteration::Generic(_) => {
                            let factory = if self
                                .module
                                .types
                                .values()
                                .any(|d| d.meta.intrinsic == Some(Intrinsic::Map))
                            {
                                "(k, v) => new MapEntry(k, v)"
                            } else {
                                "undefined"
                            };
                            w.open(format!(
                                "for (const {binding} of __metaTraversal({src}, {factory}))"
                            ));
                        }
                        Iteration::Iterator {
                            iterator,
                            has_next,
                            next,
                        } => {
                            let cursor = self.temp();
                            let method = |id| self.method(self.module.function(id));
                            w.line(format!("const {cursor} = {src}.{}();", method(iterator)));
                            w.open(format!("while ({cursor}.{}())", method(has_next)));
                            w.line(format!("const {binding} = {cursor}.{}();", method(next)));
                        }
                    }
                    self.block(pool, body, w);
                    self.entries.truncate(depth);
                    w.close();
                }
                Stmt::Switch { value, arms, .. } => {
                    self.switch(pool, *value, arms, w, |generator, block, w| {
                        generator.block(pool, block, w);
                        !matches!(
                            block.last(),
                            Some(Stmt::Return(_) | Stmt::Continue | Stmt::Break)
                        )
                    })
                }
                Stmt::Break => w.line("break;"),
                Stmt::Continue => w.line("continue;"),
            }
        }
    }
}

// A use through a field can read its native loop binding directly. Any other
// use, including passing the record to a closure, needs a materialized entry.
fn fields_only(pool: &ExprPool, name: LocalId, element: Ty) -> bool {
    let reads =
        |expr: &Expr| expr.ty == element && matches!(expr.node, Node::Local(id) if id == name);
    let mut uses = 0;
    let mut fields = 0;
    for expr in pool.nodes.as_slice() {
        if reads(expr) {
            uses += 1;
        }
        match &expr.node {
            Node::Field { receiver, .. } if reads(&pool.nodes[*receiver]) => fields += 1,
            Node::Closure(_) => return false,
            _ => {}
        }
    }
    uses == fields
}

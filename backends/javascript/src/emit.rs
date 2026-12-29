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
            .filter(|d| !d.meta.external && d.kind != Kind::Interface)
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
                            let value = self.checked(&field.ty, arg.clone(), data.meta.exported);
                            let value = self.copy(field.ty, value);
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
            w.open_fmt(format_args!("{prefix}class {name}{base}"));
            if data.kind == Kind::Struct {
                let params = data
                    .fields
                    .iter()
                    .map(|p| local(&p.name.text))
                    .collect::<Vec<_>>()
                    .join(", ");
                w.open_fmt(format_args!("constructor({params})"));
                for field in &data.fields {
                    let n = &field.name.text;
                    let value = self.checked(&field.ty, local(n), data.meta.exported);
                    let value = self.copy(field.ty, value);
                    if !field.mutable && data.fields.iter().any(|f| f.mutable) {
                        w.line_fmt(format_args!("Object.defineProperty(this, {}, {{ value: {value}, enumerable: true }});", quote(n)));
                    } else {
                        w.line_fmt(format_args!("this.{n} = {value};"));
                    }
                }
                if data.fields.iter().all(|f| !f.mutable) {
                    w.line("Object.freeze(this);");
                }
                w.close();
                if data.fields.iter().any(|f| f.mutable) {
                    let args = data
                        .fields
                        .iter()
                        .map(|f| format!("this.{}", f.name.text))
                        .collect::<Vec<_>>()
                        .join(", ");
                    w.line(format!("__metaCopy() {{ return new {name}({args}); }}"));
                }
            } else {
                for field in &data.fields {
                    w.line_fmt(format_args!("{};", member(&field.meta, &field.name.text)));
                }
                if inits.len() > 1 {
                    self.constructors(data, inits, &mut w);
                } else {
                    let init = data.constructor();
                    w.open(format!(
                        "constructor({})",
                        init.map(params).unwrap_or_default()
                    ));
                    self.initialize(data, init, &mut w);
                    w.close();
                }
                self.factories(data, inits, &mut w);
            }
            for f in data
                .methods
                .values()
                .filter(|f| f.emitted() && !f.is_init())
            {
                w.blank();
                w.open_fmt(format_args!(
                    "{}{}({})",
                    async_prefix(f.is_async),
                    self.method(f),
                    params(f)
                ));
                self.check_params(f, &mut w);
                self.block(&f.pool, &f.body, &mut w);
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
        for f in self.module.functions.values().filter(|f| f.emitted()) {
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
            self.check_params(f, &mut w);
            self.block(&f.pool, &f.body, &mut w);
            w.close();
            w.blank();
        }
        self.wrappers(&self.module.functions, &mut w);
        w.finish()
    }

    fn initialize(&mut self, data: &Nominal, init: Option<&Function>, w: &mut Writer) {
        let plan = &data.initializers[init.map_or(0, |f| f.id.index)];
        if let Some(f) = init {
            self.check_params(f, w);
        }
        if let Some((_, args)) = &plan.super_call {
            w.line(format!("super({});", self.args(&plan.pool, args)));
        }
        for (field, expr) in data.fields.iter().zip(&plan.fields) {
            let value = self.value(&plan.pool, expr);
            w.line(format!(
                "this.{} = {value};",
                member(&field.meta, &field.name.text)
            ));
        }
        if let Some(f) = init {
            self.block(&f.pool, &f.body, w);
        }
    }

    // Internal calls carry a module-private symbol, the statically resolved
    // initializer index and the evaluated arguments. Host calls enter by shape.
    fn constructors(&mut self, data: &Nominal, inits: &[Function], w: &mut Writer) {
        let name = &data.name.text;
        w.open("constructor(...__metaArgs)");
        w.line("let __metaIndex = -1;");
        w.open(format!("if (__metaArgs[0] === __metaInit_{name})"));
        w.line("__metaIndex = __metaArgs[1];");
        w.line("__metaArgs = __metaArgs[2];");
        w.close();
        for f in inits
            .iter()
            .filter(|f| f.meta.exported && f.meta.js_name.is_none())
        {
            w.line(format!(
                "else if ({}) __metaIndex = {};",
                overloads::guard(self.module, f),
                f.id.index
            ));
        }
        for f in inits {
            w.open(format!("if (__metaIndex === {})", f.id.index));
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

    fn check_params(&mut self, f: &Function, w: &mut Writer) {
        if !f.meta.exported {
            return;
        }
        for p in &f.params {
            let name = local(&p.name.text);
            let n = if p.inout {
                format!("{name}.value")
            } else {
                name
            };
            let checked = self.checked(&p.ty, n.clone(), true);
            // A native caller can retain and mutate the original in a callback.
            let checked = if p.inout {
                checked
            } else {
                self.copy(p.ty, checked)
            };
            if n != checked {
                w.line_fmt(format_args!("{n} = {checked};"));
            }
        }
    }

    pub(super) fn checked(&mut self, ty: &Ty, name: String, enabled: bool) -> String {
        if !enabled {
            return name;
        }
        match self.module.kind(*ty) {
            TyKind::Function(_) => {
                self.features.callbacks = true;
                format!("__metaCallback({name})")
            }
            TyKind::Text => {
                self.features.text = true;
                format!("__metaText({name})")
            }
            TyKind::F32 => {
                self.features.float32 = true;
                format!("__metaFloat32({name})")
            }
            TyKind::U8 => {
                self.features.uint8 = true;
                format!("__metaUInt8({name})")
            }
            TyKind::I32 | TyKind::Bool | TyKind::F64 => {
                self.features.arithmetic = true;
                format!("__meta{}({name})", self.module.name(*ty))
            }
            TyKind::Optional(inner) => {
                let checked = self.checked(&inner, name.clone(), true);
                format!("({name} === null ? null : {checked})")
            }
            TyKind::Named(n, _)
                if !self.module.types[n].meta.external
                    && self.module.types[n].kind == Kind::Struct =>
            {
                let args = self.module.types[n]
                    .fields
                    .iter()
                    .map(|f| format!("{name}.{}", f.name.text))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("({name} instanceof {n} ? {name} : new {n}({args}))")
            }
            _ => name,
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
            PatternKind::Test(Test::Int(n), _) => tests.push(format!("{value} === {n}")),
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
        w.line_fmt(format_args!(
            "const {tmp} = {};",
            self.value(pool, &pool.nodes[value])
        ));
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
                w.open_fmt(format_args!(
                    "if ({})",
                    self.operand(pool, &pool.nodes[guard])
                ));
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
                    w.line_fmt(format_args!(
                        "{keyword} {} = {};",
                        escaped(&name.name(self.module)),
                        self.value(pool, &pool.nodes[*value])
                    ));
                }
                Stmt::Assign { target, op, value } => {
                    let statement =
                        self.assignment(pool, &pool.nodes[*target], *op, &pool.nodes[*value]);
                    w.line_fmt(format_args!("{statement};"));
                }
                Stmt::Expr(expr) => {
                    w.line_fmt(format_args!("{};", self.operand(pool, &pool.nodes[*expr])))
                }
                Stmt::Return(None) => w.line("return;"),
                Stmt::Return(Some(value)) => w.line_fmt(format_args!(
                    "return {};",
                    self.value(pool, &pool.nodes[*value])
                )),
                Stmt::If {
                    binding,
                    condition,
                    yes,
                    no,
                } => {
                    let expr = self.value(pool, &pool.nodes[*condition]);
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
                    w.open_fmt(format_args!(
                        "while ({})",
                        self.operand(pool, &pool.nodes[*expr])
                    ));
                    self.block(pool, body, w);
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

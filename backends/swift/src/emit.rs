use super::*;

impl<'a> Generator<'a> {
    pub fn emit(&mut self) -> String {
        let mut w = Writer::new(4);
        for data in self.module.types.values().filter(|d| !d.meta.external) {
            let name = ident(&data.name.text);
            let prefix = access(&data.meta);
            let conformances = data
                .interfaces
                .iter()
                .map(|ty| ident(self.module.name(*ty)))
                .collect::<Vec<_>>();
            match data.kind {
                Kind::Interface => {
                    let primary = self.associated(data);
                    let parents = if conformances.is_empty() {
                        "AnyObject".into()
                    } else {
                        conformances.join(", ")
                    };
                    w.open_fmt(format_args!(
                        "{prefix}protocol {name}{}: {parents}",
                        generic_list(&primary)
                    ));
                    if data
                        .interfaces
                        .iter()
                        .all(|t| self.module.args(*t).is_empty())
                    {
                        for ty in &primary {
                            w.line_fmt(format_args!("associatedtype {ty}"));
                        }
                    }
                    self.aliases = data.generics.iter().cloned().zip(primary).collect();
                    for field in &data.fields {
                        let accessors = if field.mutable { "get set" } else { "get" };
                        w.line_fmt(format_args!(
                            "var {}: {} {{ {accessors} }}",
                            ident(&field.name.text),
                            self.ty(&field.ty)
                        ));
                    }
                    for method in data.methods.values() {
                        w.line(self.signature(method, true));
                    }
                    self.aliases.clear();
                }
                Kind::Enum => {
                    w.open_fmt(format_args!(
                        "{prefix}enum {name}{}",
                        generics(&data.generics)
                    ));
                    for case in &data.cases {
                        let name = ident(&case.name.text);
                        if case.fields.is_empty() {
                            w.line_fmt(format_args!("case {name}"));
                        } else {
                            let fields = case
                                .fields
                                .iter()
                                .map(|field| {
                                    let ty = self.ty(&field.ty);
                                    match &field.label {
                                        Some(label) => format!("{}: {ty}", ident(label)),
                                        None => ty.to_string(),
                                    }
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            w.line_fmt(format_args!("case {name}({fields})"));
                        }
                    }
                }
                Kind::Class | Kind::Struct => {
                    let keyword = if data.kind == Kind::Struct {
                        "struct"
                    } else {
                        "final class"
                    };
                    let mut parents = Vec::new();
                    if let Some(n) = &data.base {
                        parents.push(self.type_name(n));
                    }
                    parents.extend(conformances);
                    let inheritance = if parents.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", parents.join(", "))
                    };
                    w.open_fmt(format_args!(
                        "{prefix}{keyword} {name}{}{inheritance}",
                        generics(&data.generics)
                    ));
                    let mut defined = BTreeSet::new();
                    for interface in self.module.interfaces(&data.ty) {
                        let source = &self.module.types[self.module.name(interface)];
                        for (associated, concrete) in self
                            .associated(source)
                            .iter()
                            .zip(self.module.args(interface).iter())
                        {
                            if defined.insert(associated.clone()) {
                                w.line_fmt(format_args!(
                                    "{prefix}typealias {associated} = {}",
                                    self.ty(concrete)
                                ));
                            }
                        }
                    }
                    for field in &data.fields {
                        let keyword = if field.mutable { "var" } else { "let" };
                        w.line_fmt(format_args!(
                            "{}{keyword} {}: {}",
                            access(&field.meta),
                            ident(&field.name.text),
                            self.ty(&field.ty)
                        ));
                    }
                    if !data.fields.is_empty() {
                        w.blank();
                    }
                    self.initializer(data, &mut w);
                    for method in data
                        .methods
                        .values()
                        .filter(|f| !f.is_init() && f.emitted())
                    {
                        w.blank();
                        self.function(method, &mut w);
                    }
                }
            }
            w.close();
            w.blank();
        }
        for f in self.module.functions.values().filter(|f| f.emitted()) {
            self.function(f, &mut w);
            w.blank();
        }
        w.finish()
    }

    fn initializer(&mut self, data: &Nominal, w: &mut Writer) {
        let init = data.constructor();
        let parent = data
            .base
            .as_ref()
            .and_then(|b| self.module.types[b].constructor());
        let params = if let Some(f) = init {
            self.params(f)
        } else if data.kind == Kind::Struct {
            data.fields
                .iter()
                .map(|f| format!("{}: {}", ident(&f.name.text), self.parameter_type(&f.ty)))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            String::new()
        };
        let override_init = match (init, parent) {
            (Some(f), Some(base))
                if self.labels(f) == self.labels(base)
                    && f.params
                        .iter()
                        .map(|p| &p.ty)
                        .eq(base.params.iter().map(|p| &p.ty)) =>
            {
                "override "
            }
            _ => "",
        };
        let visibility = access(init.map_or(&data.meta, |f| &f.meta));
        w.open_fmt(format_args!("{visibility}{override_init}init({params})"));
        for field in &data.fields {
            let name = ident(&field.name.text);
            let value = field
                .initial
                .as_ref()
                .map(|v| self.expr(&data.initializers, v))
                .unwrap_or_else(|| name.clone());
            w.line_fmt(format_args!("self.{name} = {value}"));
        }
        if let Some(f) = init {
            if let (Some(args), Some(base)) = (&f.super_args, parent) {
                w.line_fmt(format_args!(
                    "super.init({})",
                    self.arguments(&data.initializers, args, &self.labels(base))
                ));
            }
            self.block(&f.pool, &f.body, w);
        }
        w.close();
    }

    fn params(&mut self, f: &Function) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(20 * f.params.len());
        let labels = self.labels(f);
        for (i, (p, label)) in f.params.iter().zip(labels).enumerate() {
            if i != 0 {
                out.push_str(", ");
            }
            if label != p.name.text {
                write!(out, "{} ", escaped(&label)).unwrap();
            }
            write!(
                out,
                "{}: {}",
                escaped(&p.name.text),
                self.parameter_type(&p.ty)
            )
            .unwrap();
        }
        out
    }

    fn signature(&mut self, f: &Function, protocol: bool) -> String {
        let prefix = if protocol { "" } else { access(&f.meta) };
        let effect = if f.is_async { " async" } else { "" };
        let isolation = if f.is_async {
            "nonisolated(nonsending) "
        } else {
            ""
        };
        let mut params = self.params(f);
        if self.callers.contains(&f.id) {
            if !params.is_empty() {
                params.push_str(", ");
            }
            params.push_str("__metaIsolation: isolated (any Actor)?");
            if !protocol {
                params.push_str(" = #isolation");
            }
        }
        let qualifier = if f.overrides { "override " } else { "" };
        let result = if f.result == Ty::UNIT {
            String::new()
        } else {
            format!(" -> {}", self.ty(&f.result))
        };
        format!(
            "{prefix}{qualifier}{isolation}func {}{}({}){effect}{result}",
            self.function_name(f),
            generic_list(
                &f.generics
                    .iter()
                    .map(|n| match f.bounds.get(n) {
                        Some(bound) => format!(
                            "{}: {}",
                            ident(n),
                            self.ty(bound).trim_start_matches("any ")
                        ),
                        None => ident(n),
                    })
                    .collect::<Vec<_>>()
            ),
            params
        )
    }

    fn function(&mut self, f: &Function, w: &mut Writer) {
        w.open(self.signature(f, false));
        self.forwards_isolation = self.callers.contains(&f.id);
        self.block(&f.pool, &f.body, w);
        self.forwards_isolation = false;
        w.close();
    }

    fn pattern(
        &self,
        pool: &ExprPool,
        pattern: &Pattern,
        bindings: &mut Vec<String>,
        tests: &mut Vec<String>,
    ) -> String {
        match &pattern.kind {
            PatternKind::Any => "_".into(),
            PatternKind::Bind(id) => {
                let name = ident(&id.name(self.module));
                bindings.push(name.clone());
                format!("let {name}")
            }
            PatternKind::Test(Test::Present, children) => {
                format!(
                    ".some({})",
                    self.pattern(pool, &pool.patterns[*children][0], bindings, tests)
                )
            }
            PatternKind::Test(Test::Null, _) => "nil".into(),
            PatternKind::Test(Test::Int(n), _) => n.to_string(),
            PatternKind::Test(Test::Bool(b), _) => b.to_string(),
            PatternKind::Test(Test::Text(s), _) => {
                // Swift String patterns normalize Unicode. Meta compares exact scalars.
                let temp = format!("__metaString{}", tests.len());
                tests.push(format!("{temp}.utf8.elementsEqual({}.utf8)", quote(s)));
                format!("let {temp}")
            }
            PatternKind::Test(Test::Case(index), children) => {
                let data = &self.module.types[self.module.name(pattern.ty)];
                let case = &data.cases[*index];
                let mut result = format!(".{}", ident(&case.name.text));
                let fields = &pool.patterns[*children];
                if !fields.iter().all(|p| matches!(p.kind, PatternKind::Any)) {
                    let args = fields
                        .iter()
                        .zip(&case.fields)
                        .map(|(p, field)| {
                            labeled(
                                field.label.as_deref().unwrap_or("_"),
                                self.pattern(pool, p, bindings, tests),
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    result.push_str(&format!("({args})"));
                }
                result
            }
        }
    }

    pub(super) fn switch<B>(
        &mut self,
        pool: &ExprPool,
        value: ExprId,
        arms: &[Arm<B>],
        w: &mut Writer,
        emit: impl Fn(&mut Self, &B, &mut Writer),
    ) {
        w.open_fmt(format_args!(
            "switch {}",
            self.operand(pool, &pool.nodes[value])
        ));
        for arm in arms {
            let mut bindings = Vec::new();
            let mut tests = Vec::new();
            let pattern =
                self.pattern(pool, &pool.patterns[arm.pattern], &mut bindings, &mut tests);
            if let Some(guard) = arm.guard {
                tests.push(format!("({})", self.operand(pool, &pool.nodes[guard])));
            }
            let guard = if tests.is_empty() {
                String::new()
            } else {
                format!(" where {}", tests.join(" && "))
            };
            w.line(format!("case {pattern}{guard}:"));
            w.indent();
            // Bindings may only be used by the guard or disappear after inlining.
            for name in bindings {
                w.line(format!("_ = {name}"));
            }
            emit(self, &arm.body, w);
            w.dedent();
        }
        w.close();
    }

    pub(super) fn block(&mut self, pool: &ExprPool, body: &Block, w: &mut Writer) {
        for stmt in body {
            match stmt {
                Stmt::Local {
                    name,
                    mutable,
                    ty,
                    value,
                } => {
                    let keyword = if *mutable { "var" } else { "let" };
                    w.line_fmt(format_args!(
                        "{keyword} {}: {} = {}",
                        escaped(&name.name(self.module)),
                        self.ty(ty),
                        self.operand(pool, &pool.nodes[*value])
                    ));
                }
                Stmt::Assign { target, value } => w.line_fmt(format_args!(
                    "{} = {}",
                    self.operand(pool, &pool.nodes[*target]),
                    self.operand(pool, &pool.nodes[*value])
                )),
                Stmt::Expr(expr) => {
                    let discard = if pool.nodes[*expr].ty != Ty::UNIT {
                        "_ = "
                    } else {
                        ""
                    };
                    w.line_fmt(format_args!(
                        "{discard}{}",
                        self.operand(pool, &pool.nodes[*expr])
                    ));
                }
                Stmt::Return(None) => w.line("return"),
                Stmt::Return(Some(expr)) => w.line_fmt(format_args!(
                    "return {}",
                    self.operand(pool, &pool.nodes[*expr])
                )),
                Stmt::If {
                    binding,
                    condition,
                    yes,
                    no,
                } => {
                    let prefix = binding
                        .as_ref()
                        .map(|n| format!("let {} = ", ident(n)))
                        .unwrap_or_default();
                    w.open_fmt(format_args!(
                        "if {prefix}{}",
                        self.operand(pool, &pool.nodes[*condition])
                    ));
                    self.block(pool, yes, w);
                    if !no.is_empty() {
                        w.branch("else");
                        self.block(pool, no, w);
                    }
                    w.close();
                }
                Stmt::While(condition, block) => {
                    w.open_fmt(format_args!(
                        "while {}",
                        self.operand(pool, &pool.nodes[*condition])
                    ));
                    self.block(pool, block, w);
                    w.close();
                }
                Stmt::Switch(value, arms) => {
                    self.switch(pool, *value, arms, w, |generator, block, w| {
                        if block.is_empty() {
                            w.line("break");
                        }
                        generator.block(pool, block, w);
                    })
                }
                Stmt::Break => w.line("break"),
                Stmt::Continue => w.line("continue"),
            }
        }
    }
}

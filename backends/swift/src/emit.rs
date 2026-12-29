use super::*;

#[derive(Default)]
struct PatternPlan {
    head: String,
    bindings: Vec<String>,
    tests: Vec<String>,
    projections: Vec<String>,
    raw_count: usize,
}

impl<'a> Generator<'a> {
    fn type_parameter(&mut self, name: &str, param: Ty) -> String {
        let bounds = self
            .module
            .bounds(param)
            .iter()
            .map(|t| self.ty(t))
            .collect::<Vec<_>>();
        if bounds.is_empty() {
            return name.to_owned();
        }
        format!("{name}: {}", bounds.join(" & "))
    }

    fn nominal_parameters(&mut self, data: &Nominal) -> String {
        generic_list(
            &data
                .generics
                .iter()
                .zip(&data.type_params)
                .map(|(name, &param)| self.type_parameter(&ident(name), param))
                .collect::<Vec<_>>(),
        )
    }

    pub fn emit(&mut self) -> String {
        let mut w = Writer::new(4);
        // An associated type may have the same name as a top-level type.
        // Give the global a distinct spelling inside that member scope.
        let mut globals = BTreeSet::new();
        for data in self
            .module
            .types
            .values()
            .filter(|d| !d.meta.host && d.meta.intrinsic.is_none())
        {
            for member in data.associated.keys() {
                if let Some(global) = self.module.types.get(member)
                    && globals.insert(member)
                {
                    let (params, args) = if global.kind == Kind::Interface {
                        (String::new(), String::new())
                    } else {
                        (self.nominal_parameters(global), generics(&global.generics))
                    };
                    let access = if global.meta.host || global.meta.exported {
                        "public "
                    } else {
                        ""
                    };
                    w.line(format!(
                        "{access}typealias __metaGlobal_{member}{params} = {}{args}",
                        self.type_name(member)
                    ));
                }
            }
        }
        for data in self
            .module
            .types
            .values()
            .filter(|d| !d.meta.host && d.meta.intrinsic.is_none())
        {
            for member in data
                .associated
                .keys()
                .filter(|name| globals.contains(*name))
            {
                self.aliases
                    .insert(member.to_owned(), format!("__metaGlobal_{member}"));
            }
            let name = ident(&data.name.text);
            let prefix = access(&data.meta);
            match data.kind {
                Kind::Interface => self.interface(data, &mut w),
                Kind::Enum => {
                    w.open_fmt(format_args!(
                        "{prefix}enum {name}{}",
                        self.nominal_parameters(data)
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
                Kind::Class | Kind::Data => {
                    let keyword = if data.kind == Kind::Data {
                        "struct"
                    } else {
                        "final class"
                    };
                    let mut parents = Vec::new();
                    if let Some(n) = &data.base {
                        parents.push(self.type_name(n));
                    }
                    parents.extend(data.interfaces.iter().map(|t| self.conformance(*t)));
                    let inheritance = if parents.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", parents.join(", "))
                    };
                    w.open_fmt(format_args!(
                        "{prefix}{keyword} {name}{}{inheritance}",
                        self.nominal_parameters(data)
                    ));
                    for (key, item) in &data.associated {
                        w.line_fmt(format_args!(
                            "{prefix}typealias {} = {}",
                            ident(key),
                            self.ty(&item.ty)
                        ));
                    }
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
                        // Structural equality can be synthesized at another call
                        // site in this file, including for a private data field.
                        let visibility =
                            if data.kind == Kind::Data && field.meta.access == Access::Private {
                                "fileprivate "
                            } else {
                                access(&field.meta)
                            };
                        w.line_fmt(format_args!(
                            "{}{keyword} {}: {}",
                            visibility,
                            ident(&field.name.text),
                            self.ty(&field.ty)
                        ));
                    }
                    if !data.fields.is_empty() {
                        w.blank();
                    }
                    if data.methods.contains_key(INIT) {
                        for init in data.methods.overloads(INIT) {
                            self.initializer(data, Some(init), &mut w);
                        }
                    } else {
                        self.initializer(data, None, &mut w);
                    }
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
            // In a generic extension the concrete sibling cannot win a
            // second overload search after an explicit Meta specialization.
            if data.kind == Kind::Interface {
                for f in data.methods.values() {
                    if !self.overloaded_requirements.contains(&f.id) {
                        continue;
                    }
                    self.forwards_isolation = self.callers.contains(&f.id);
                    w.open(format!("extension {name}"));
                    let helper = self.function_name(f);
                    w.open(self.named_signature(f, &helper, "fileprivate ", false));
                    self.forward(f, &format!("self.{}", ident(&f.name.text)), &mut w);
                    w.close();
                    w.close();
                    self.forwards_isolation = false;
                }
            }
            self.aliases.clear();
            w.blank();
        }
        for f in self
            .module
            .functions
            .values()
            .filter(|f| f.emitted() && (!f.meta.trusted || f.meta.exported))
        {
            self.function(f, &mut w);
            w.blank();
        }
        self.emit_optional_witnesses(&mut w);
        self.support(&mut w);
        w.finish()
    }

    pub(super) fn interface(&mut self, data: &Nominal, w: &mut Writer) {
        let name = self.type_name(&data.name.text);
        let prefix = access(&data.meta);
        let conformances = data
            .interfaces
            .iter()
            .map(|ty| self.conformance(*ty))
            .collect::<Vec<_>>();

        let primary = self.associated(data);
        self.aliases
            .extend(data.generics.iter().cloned().zip(primary.iter().cloned()));
        let parents = if conformances.is_empty() {
            String::new()
        } else {
            format!(": {}", conformances.join(", "))
        };
        let mut equalities = Vec::new();
        for parent in &data.interfaces {
            let source = &self.module.types[self.module.name(*parent)];
            for (n, t) in self
                .associated(source)
                .iter()
                .zip(self.module.args(*parent).iter())
            {
                equalities.push(format!("{n} == {}", self.ty(t)));
            }
        }
        let constraints = if equalities.is_empty() {
            String::new()
        } else {
            format!(" where {}", equalities.join(", "))
        };
        w.open_fmt(format_args!(
            "{prefix}protocol {name}{}{parents}{constraints}",
            generic_list(&primary)
        ));
        for (name, &param) in primary.iter().zip(&data.type_params) {
            let ty = self.type_parameter(name, param);
            w.line_fmt(format_args!("associatedtype {ty}"));
        }
        for (key, item) in &data.associated {
            let ty = self.type_parameter(&ident(key), item.ty);
            w.line_fmt(format_args!("associatedtype {ty}"));
        }
        for field in &data.fields {
            let accessors = if field.mutable {
                "get nonmutating set"
            } else {
                "get"
            };
            w.line_fmt(format_args!(
                "var {}: {} {{ {accessors} }}",
                ident(&field.name.text),
                self.ty(&field.ty)
            ));
        }
        for method in data.methods.values() {
            w.line(self.signature(method, true, false));
        }

        if data.meta.intrinsic == Some(Intrinsic::Traversable) {
            w.line("associatedtype __MetaCursor: Swift.IteratorProtocol<Traversable_T>");
            w.line("func __metaIterator() -> __MetaCursor");
        }
    }

    pub(super) fn conformance(&mut self, ty: Ty) -> String {
        if let Some(id) = self.module.intrinsic(ty) {
            self.features.active.insert(id);
        }
        self.type_name(self.module.name(ty))
    }

    fn initializer(&mut self, data: &Nominal, init: Option<&Function>, w: &mut Writer) {
        let plan = data.initializers.get(init.map_or(0, |f| f.id.index));
        let params = if let Some(f) = init {
            self.params(f)
        } else if data.kind == Kind::Data {
            data.fields
                .iter()
                .map(|f| format!("{}: {}", ident(&f.name.text), self.parameter_type(&f.ty)))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            String::new()
        };
        let overrides = init.is_some_and(|f| {
            data.base.as_ref().is_some_and(|b| {
                self.module.types[b]
                    .methods
                    .overloads(INIT)
                    .iter()
                    .any(|base| {
                        self.labels(f) == self.labels(base)
                            && f.params
                                .iter()
                                .map(|p| p.ty)
                                .eq(base.params.iter().map(|p| p.ty))
                    })
            })
        });
        let override_init = if overrides { "override " } else { "" };
        let visibility = access(init.map_or(&data.meta, |f| &f.meta));
        w.open_fmt(format_args!("{visibility}{override_init}init({params})"));
        for (i, field) in data.fields.iter().enumerate() {
            let name = ident(&field.name.text);
            let value = plan
                .map(|p| self.expr(&p.pool, &p.fields[i]))
                .unwrap_or_else(|| name.clone());
            w.line_fmt(format_args!("self.{name} = {value}"));
        }
        if let Some(f) = init {
            if let Some(plan) = plan
                && let Some((id, args)) = &plan.super_call
            {
                let labels = self.labels(self.module.function(id));
                w.line_fmt(format_args!(
                    "super.init({})",
                    self.arguments(&plan.pool, args, &labels, None)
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
            write!(out, "{}: ", escaped(&p.name.text)).unwrap();
            if let Some(mode) = self.borrows.get(&f.id).and_then(|sig| sig.get(&i)) {
                if *mode == storage::Mode::Write {
                    out.push_str("inout ");
                }
                out.push_str(&self.array_type(p.ty));
            } else {
                out.push_str(&self.parameter_type(&p.ty));
            }
        }
        out
    }

    fn signature(&mut self, f: &Function, protocol: bool, wrapper: bool) -> String {
        let prefix = if protocol {
            ""
        } else if self.is_helper(f) || (!wrapper && self.generic_overload(f)) {
            "fileprivate "
        } else {
            access(&f.meta)
        };
        let name = if wrapper || protocol {
            ident(&f.name.text)
        } else {
            self.function_name(f)
        };
        self.named_signature(f, &name, prefix, protocol)
    }

    pub(super) fn named_signature(
        &mut self,
        f: &Function,
        name: &str,
        prefix: &str,
        protocol: bool,
    ) -> String {
        if f.meta.getter {
            return format!("{prefix}var {name}: {}", self.ty(&f.result));
        }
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
        let qualifier = if f.overrides {
            "override "
        } else if f.meta.is_static {
            "static "
        } else {
            ""
        };
        let result = if f.result == Ty::UNIT {
            String::new()
        } else {
            format!(" -> {}", self.ty(&f.result))
        };
        format!(
            "{prefix}{qualifier}{isolation}func {name}{}({}){effect}{result}",
            generic_list(
                &f.generics
                    .iter()
                    .zip(&f.type_params)
                    .map(|(n, &param)| self.type_parameter(&ident(n), param))
                    .collect::<Vec<_>>()
            ),
            params
        )
    }

    fn forward(&self, f: &Function, name: &str, w: &mut Writer) {
        let params = f
            .params
            .iter()
            .map(|p| ident(&p.name.text))
            .collect::<Vec<_>>()
            .join(", ");
        let args = self.isolated_arguments(f, params);
        let effect = if f.is_async { "await " } else { "" };
        w.line(format!("return {effect}{name}({args})"));
    }

    pub(super) fn function(&mut self, f: &Function, w: &mut Writer) {
        self.forwards_isolation = self.callers.contains(&f.id);
        if (f.meta.exported || f.id.owner.is_some()) && self.generic_overload(f) {
            w.open(self.signature(f, false, true));
            self.forward(f, &self.function_name(f), w);
            w.close();
        }
        w.open(self.signature(f, false, false));
        self.arrays = self.arrays_for(f);
        self.block(&f.pool, &f.body, w);
        self.arrays.clear();
        self.forwards_isolation = false;
        w.close();
    }

    fn pattern(&self, pool: &ExprPool, pattern: &Pattern, plan: &mut PatternPlan) -> String {
        match &pattern.kind {
            PatternKind::Any => "_".into(),
            PatternKind::Bind(id) => {
                let name = ident(&id.name(self.module));
                plan.bindings.push(name.clone());
                format!("let {name}")
            }
            PatternKind::Test(Test::Present, children) => {
                format!(
                    ".some({})",
                    self.pattern(pool, &pool.patterns[*children][0], plan)
                )
            }
            PatternKind::Test(Test::Null, _) => "nil".into(),
            PatternKind::Test(Test::Int(n), _) => n.to_string(),
            PatternKind::Test(Test::Bool(b), _) => b.to_string(),
            PatternKind::Test(Test::Text(s), _) => {
                // Swift String patterns normalize Unicode. Meta compares exact scalars.
                let temp = format!("__metaString{}", plan.tests.len());
                plan.tests
                    .push(format!("{temp}.utf8.elementsEqual({}.utf8)", quote(s)));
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
                            let value = if !matches!(p.kind, PatternKind::Any)
                                && expressions::needs_flatten(
                                    self.module,
                                    &field.ty,
                                    &data.generics,
                                    &self.module.args(pattern.ty),
                                ) {
                                // A Swift host can supply either nil or .some(nil).
                                // Match the flattened value before exposing its bindings.
                                let raw = format!("__metaRaw{}", plan.raw_count);
                                plan.raw_count += 1;
                                let slot = plan.projections.len();
                                plan.projections.push(String::new());
                                let nested = self.pattern(pool, p, plan);
                                plan.projections[slot] = format!("case {nested} = ({raw} ?? nil)");
                                format!("let {raw}")
                            } else {
                                self.pattern(pool, p, plan)
                            };
                            labeled(field.label.as_deref().unwrap_or("_"), value)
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
        conditional: bool,
        w: &mut Writer,
        emit: impl Fn(&mut Self, &B, &mut Writer) -> bool,
    ) {
        let subject = self.operand(pool, &pool.nodes[value]);
        let plans = arms
            .iter()
            .map(|arm| {
                let mut plan = PatternPlan::default();
                plan.head = self.pattern(pool, &pool.patterns[arm.pattern], &mut plan);
                if let Some(guard) = arm.guard {
                    plan.tests
                        .push(format!("({})", self.operand(pool, &pool.nodes[guard])));
                }
                plan
            })
            .collect::<Vec<_>>();
        if conditional && arms.len() == 1 && plans[0].head == "_" {
            w.open("do");
            w.line_fmt(format_args!("_ = {subject}"));
            emit(self, &arms[0].body, w);
            w.close();
            return;
        }
        // A Swift switch cannot bind a second pattern inside a where clause.
        // Conditional matching keeps each projection linear and evaluates the
        // subject once, even when multiple fields need optional flattening.
        if conditional || plans.iter().any(|p| !p.projections.is_empty()) {
            w.open("do");
            w.line_fmt(format_args!("let __metaSubject = {subject}"));
            let mut total = false;
            for (i, (arm, plan)) in arms.iter().zip(plans).enumerate() {
                let mut conditions = vec![format!("case {} = __metaSubject", plan.head)];
                conditions.extend(plan.projections);
                conditions.extend(plan.tests);
                let header = format!("if {}", conditions.join(", "));
                if i == 0 {
                    w.open(header);
                } else if plan.head == "_" && arm.guard.is_none() {
                    w.branch("else");
                    total = true;
                } else {
                    w.branch(&format!("else {header}"));
                }
                for name in plan.bindings {
                    w.line(format!("_ = {name}"));
                }
                emit(self, &arm.body, w);
            }
            if !total {
                w.branch("else");
                w.line("preconditionFailure(\"Unreachable pattern\")");
            }
            w.close();
            w.close();
            return;
        }
        w.open_fmt(format_args!("switch {subject}"));
        for (arm, plan) in arms.iter().zip(plans) {
            let guard = if plan.tests.is_empty() {
                String::new()
            } else {
                format!(" where {}", plan.tests.join(" && "))
            };
            w.line(format!("case {}{guard}:", plan.head));
            w.indent();
            // Bindings may only be used by the guard or disappear after inlining.
            for name in plan.bindings {
                w.line(format!("_ = {name}"));
            }
            if emit(self, &arm.body, w) {
                w.line("break");
            }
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
                    if let Some(&mode) = self.arrays.get(name) {
                        let keyword = if mode == storage::Mode::Write {
                            "var"
                        } else {
                            "let"
                        };
                        let init = match &pool.nodes[*value].node {
                            Node::Call {
                                receiver: Some(r), ..
                            } => self.expr(pool, &pool.nodes[*r]),
                            Node::Call { args, .. } => {
                                format!("[{}]", self.arguments(pool, &pool.nodes[*args], &[], None))
                            }
                            _ => unreachable!(),
                        };
                        w.line(format!(
                            "{keyword} {}: {} = {init}",
                            escaped(&name.name(self.module)),
                            self.array_type(*ty)
                        ));
                        continue;
                    }
                    let keyword = if *mutable { "var" } else { "let" };
                    w.line_fmt(format_args!(
                        "{keyword} {}: {} = {}",
                        escaped(&name.name(self.module)),
                        self.ty(ty),
                        self.operand(pool, &pool.nodes[*value])
                    ));
                }
                Stmt::Assign { target, op, value } => {
                    self.assign(w, pool, &pool.nodes[*target], *op, &pool.nodes[*value]);
                }
                Stmt::ForEach {
                    source,
                    name,
                    body,
                    plan,
                    ..
                } => {
                    self.for_each(w, pool, &pool.nodes[*source], *name, body, plan);
                }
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
                Stmt::Switch {
                    value,
                    arms,
                    conditional,
                } => self.switch(
                    pool,
                    *value,
                    arms,
                    *conditional,
                    w,
                    |generator, block, w| {
                        generator.block(pool, block, w);
                        block.is_empty()
                    },
                ),
                Stmt::Break => w.line("break"),
                Stmt::Continue => w.line("continue"),
            }
        }
    }
}

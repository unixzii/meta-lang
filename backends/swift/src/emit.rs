use super::*;

impl Generator<'_> {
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
                    w.open(format!(
                        "{prefix}protocol {name}{}: {parents}",
                        generic_list(&primary)
                    ));
                    if data
                        .interfaces
                        .iter()
                        .all(|t| self.module.args(*t).is_empty())
                    {
                        for ty in &primary {
                            w.line(format!("associatedtype {ty}"));
                        }
                    }
                    self.aliases = data.generics.iter().cloned().zip(primary).collect();
                    for field in &data.fields {
                        let accessors = if field.mutable { "get set" } else { "get" };
                        w.line(format!(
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
                    w.open(format!("{prefix}enum {name}"));
                    for n in &data.cases {
                        w.line(format!("case {}", ident(n)));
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
                    w.open(format!(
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
                                w.line(format!(
                                    "{prefix}typealias {associated} = {}",
                                    self.ty(concrete)
                                ));
                            }
                        }
                    }
                    for field in &data.fields {
                        let keyword = if field.mutable { "var" } else { "let" };
                        w.line(format!(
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
                .map(|f| format!("{}: {}", ident(&f.name.text), self.ty(&f.ty)))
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
        w.open(format!("{visibility}{override_init}init({params})"));
        for field in &data.fields {
            let name = ident(&field.name.text);
            let value = field
                .initial
                .as_ref()
                .map(|v| self.expr(&data.initializers, v))
                .unwrap_or_else(|| name.clone());
            w.line(format!("self.{name} = {value}"));
        }
        if let Some(f) = init {
            if let (Some(args), Some(base)) = (&f.super_args, parent) {
                w.line(format!(
                    "super.init({})",
                    self.arguments(&data.initializers, args, &self.labels(base))
                ));
            }
            self.block(&f.pool, &f.body, w);
        }
        w.close();
    }

    fn params(&mut self, f: &Function) -> String {
        f.params
            .iter()
            .zip(self.labels(f))
            .map(|(p, label)| {
                let name = ident(&p.name.text);
                let prefix = if label == p.name.text {
                    String::new()
                } else {
                    format!("{} ", ident(&label))
                };
                format!("{prefix}{name}: {}", self.ty(&p.ty))
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn signature(&mut self, f: &Function, protocol: bool) -> String {
        let prefix = if protocol { "" } else { access(&f.meta) };
        let qualifier = if f.overrides { "override " } else { "" };
        let result = if f.result == Ty::UNIT {
            String::new()
        } else {
            format!(" -> {}", self.ty(&f.result))
        };
        format!(
            "{prefix}{qualifier}func {}{}({}){result}",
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
            self.params(f)
        )
    }

    fn function(&mut self, f: &Function, w: &mut Writer) {
        w.open(self.signature(f, false));
        self.block(&f.pool, &f.body, w);
        w.close();
    }

    fn block(&mut self, pool: &ExprPool, body: &Block, w: &mut Writer) {
        for stmt in body {
            match stmt {
                Stmt::Local {
                    name,
                    mutable,
                    ty,
                    value,
                } => {
                    let keyword = if *mutable { "var" } else { "let" };
                    w.line(format!(
                        "{keyword} {}: {} = {}",
                        ident(&name.name(self.module)),
                        self.ty(ty),
                        self.expr(pool, &pool.nodes[*value])
                    ));
                }
                Stmt::Assign { target, value } => w.line(format!(
                    "{} = {}",
                    self.expr(pool, &pool.nodes[*target]),
                    self.expr(pool, &pool.nodes[*value])
                )),
                Stmt::Expr(expr) => {
                    let discard = if pool.nodes[*expr].ty != Ty::UNIT {
                        "_ = "
                    } else {
                        ""
                    };
                    w.line(format!("{discard}{}", self.expr(pool, &pool.nodes[*expr])));
                }
                Stmt::Return(None) => w.line("return"),
                Stmt::Return(Some(expr)) => {
                    w.line(format!("return {}", self.expr(pool, &pool.nodes[*expr])))
                }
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
                    w.open(format!(
                        "if {prefix}{}",
                        self.expr(pool, &pool.nodes[*condition])
                    ));
                    self.block(pool, yes, w);
                    if !no.is_empty() {
                        w.branch("else");
                        self.block(pool, no, w);
                    }
                    w.close();
                }
                Stmt::While(condition, block) => {
                    w.open(format!(
                        "while {}",
                        self.expr(pool, &pool.nodes[*condition])
                    ));
                    self.block(pool, block, w);
                    w.close();
                }
                Stmt::Switch(value, arms) => {
                    w.open(format!("switch {}", self.expr(pool, &pool.nodes[*value])));
                    for arm in arms {
                        let bind = arm
                            .binding
                            .as_ref()
                            .map(|n| format!("(let {})", ident(n)))
                            .unwrap_or_default();
                        let label = arm
                            .pattern
                            .as_ref()
                            .map(|n| format!("case .{}{bind}:", ident(n)))
                            .unwrap_or_else(|| "default:".into());
                        w.line(label);
                        w.indent();
                        if arm.body.is_empty() {
                            w.line("break");
                        }
                        self.block(pool, &arm.body, w);
                        w.dedent();
                    }
                    w.close();
                }
                Stmt::Break => w.line("break"),
                Stmt::Continue => w.line("continue"),
            }
        }
    }
}

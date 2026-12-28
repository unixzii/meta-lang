use super::*;

fn params(f: &Function) -> String {
    f.params
        .iter()
        .map(|p| local(&p.name.text))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Generator<'_> {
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
                let cases = data
                    .cases
                    .iter()
                    .map(|c| format!("{c}: {}", quote(c)))
                    .collect::<Vec<_>>()
                    .join(", ");
                w.line(format!(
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
            w.open(format!("{prefix}class {name}{base}"));
            if data.kind == Kind::Struct {
                let params = data
                    .fields
                    .iter()
                    .map(|p| local(&p.name.text))
                    .collect::<Vec<_>>()
                    .join(", ");
                w.open(format!("constructor({params})"));
                for field in &data.fields {
                    let n = &field.name.text;
                    let value = self.checked(&field.ty, local(n), data.meta.exported);
                    w.line(format!("this.{n} = {value};"));
                }
                w.line("Object.freeze(this);");
            } else {
                for field in &data.fields {
                    w.line(format!("{};", member(&field.meta, &field.name.text)));
                }
                let init = data.constructor();
                w.open(format!(
                    "constructor({})",
                    init.map(params).unwrap_or_default()
                ));
                if let Some(f) = init {
                    self.check_params(f, &mut w);
                    if let Some(args) = &f.super_args {
                        w.line(format!("super({});", self.args(&data.initializers, args)));
                    }
                }
                for field in &data.fields {
                    let value = self.expr(&data.initializers, field.initial.as_ref().unwrap());
                    w.line(format!(
                        "this.{} = {value};",
                        member(&field.meta, &field.name.text)
                    ));
                }
                if let Some(f) = init {
                    self.block(&f.pool, &f.body, &mut w);
                }
            }
            w.close();
            for f in data
                .methods
                .values()
                .filter(|f| f.emitted() && !f.is_init())
            {
                w.blank();
                w.open(format!("{}({})", self.method(f), params(f)));
                self.check_params(f, &mut w);
                self.block(&f.pool, &f.body, &mut w);
                w.close();
            }
            w.close();
            w.blank();
        }
        for f in self.module.functions.values().filter(|f| f.emitted()) {
            w.open(format!(
                "{}function {}({})",
                export(&f.meta),
                f.id.name,
                params(f)
            ));
            self.check_params(f, &mut w);
            self.block(&f.pool, &f.body, &mut w);
            w.close();
            w.blank();
        }
        w.finish()
    }

    fn check_params(&mut self, f: &Function, w: &mut Writer) {
        if !f.meta.exported {
            return;
        }
        for p in &f.params {
            let n = local(&p.name.text);
            let checked = self.checked(&p.ty, n.clone(), true);
            if n != checked {
                w.line(format!("{n} = {checked};"));
            }
        }
    }

    fn checked(&mut self, ty: &Ty, name: String, enabled: bool) -> String {
        if !enabled {
            return name;
        }
        match self.module.kind(*ty) {
            TyKind::Text => {
                self.features.text = true;
                format!("__metaText({name})")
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

    fn block(&mut self, pool: &ExprPool, block: &Block, w: &mut Writer) {
        for stmt in block {
            match stmt {
                Stmt::Local {
                    name,
                    mutable,
                    value,
                    ..
                } => {
                    let keyword = if *mutable { "let" } else { "const" };
                    w.line(format!(
                        "{keyword} {} = {};",
                        local(&name.name(self.module)),
                        self.expr(pool, &pool.nodes[*value])
                    ));
                }
                Stmt::Assign { target, value } => w.line(format!(
                    "{} = {};",
                    self.expr(pool, &pool.nodes[*target]),
                    self.expr(pool, &pool.nodes[*value])
                )),
                Stmt::Expr(expr) => w.line(format!("{};", self.expr(pool, &pool.nodes[*expr]))),
                Stmt::Return(None) => w.line("return;"),
                Stmt::Return(Some(value)) => {
                    w.line(format!("return {};", self.expr(pool, &pool.nodes[*value])))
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
                        w.line(format!("const {tmp} = {expr};"));
                        w.open(format!("if ({tmp} !== null)"));
                        w.line(format!("const {} = {tmp};", local(n)));
                    } else {
                        w.open(format!("if ({expr})"));
                    }
                    self.block(pool, yes, w);
                    if !no.is_empty() {
                        w.branch("else");
                        self.block(pool, no, w);
                    }
                    w.close();
                }
                Stmt::While(expr, body) => {
                    w.open(format!("while ({})", self.expr(pool, &pool.nodes[*expr])));
                    self.block(pool, body, w);
                    w.close();
                }
                Stmt::Switch(value, arms) => {
                    let tmp = self.temp();
                    let tag =
                        if matches!(self.module.kind(pool.nodes[*value].ty), TyKind::Result(..)) {
                            ".tag"
                        } else {
                            ""
                        };
                    w.line(format!(
                        "const {tmp} = {};",
                        self.expr(pool, &pool.nodes[*value])
                    ));
                    w.open(format!("switch ({tmp}{tag})"));
                    for arm in arms {
                        let label = arm
                            .pattern
                            .as_ref()
                            .map(|p| format!("case {}:", quote(p)))
                            .unwrap_or_else(|| "default:".into());
                        w.open(label);
                        if let Some(n) = &arm.binding {
                            w.line(format!("const {} = {tmp}.value;", local(n)));
                        }
                        self.block(pool, &arm.body, w);
                        if !matches!(arm.body.last(), Some(Stmt::Return(_) | Stmt::Continue)) {
                            w.line("break;");
                        }
                        w.close();
                    }
                    w.close();
                }
                Stmt::Break => w.line("break;"),
                Stmt::Continue => w.line("continue;"),
            }
        }
    }
}

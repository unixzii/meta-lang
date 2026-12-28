use super::*;

impl Generator<'_> {
    pub fn args(&mut self, args: &[Expr]) -> String {
        args.iter()
            .map(|a| self.expr(a))
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn expr(&mut self, expr: &Expr) -> String {
        match &expr.node {
            Node::Int(n) => n.to_string(),
            Node::Float(n) => format!("{n:?}"),
            Node::Bool(b) => b.to_string(),
            Node::Text(s) => quote(s),
            Node::Local(n) => local(&n.name(self.module)),
            Node::Null => "null".into(),
            Node::This => "this".into(),
            Node::Super => "super".into(),
            Node::Case(n) => format!("{}.{n}", self.module.name(expr.ty)),
            Node::Coerce(value) => self.expr(value),
            Node::Field {
                receiver,
                owner,
                name,
            } => {
                let field = self.module.types[owner].field(name).unwrap();
                format!("{}.{}", self.expr(receiver), member(&field.meta, name))
            }
            Node::Call {
                target,
                receiver,
                args,
                ..
            } => {
                let recv = receiver.as_ref().map(|r| self.expr(r));
                let args = self.args(args);
                match target {
                    Target::Construct => {
                        format!("new {}({args})", self.type_name(self.module.name(expr.ty)))
                    }
                    Target::Function(id) => {
                        let f = self.module.function(id);
                        if let Some(r) = recv {
                            format!("{r}.{}({args})", self.method(f))
                        } else {
                            format!("{}({args})", symbol(&f.meta, &id.name))
                        }
                    }
                    Target::Builtin(op) => self.builtin(*op, recv.unwrap_or_default(), args),
                }
            }
            Node::Unary(op, arg) => {
                let inner = self.expr(arg);
                match op {
                    Unary::Negate if expr.ty == Ty::I32 => format!("(-({inner}) | 0)"),
                    Unary::Negate => format!("(-({inner}))"),
                    Unary::Not => format!("(!{inner})"),
                }
            }
            Node::Binary(op, lhs, rhs) => {
                let l = self.expr(lhs);
                let r = self.expr(rhs);
                self.binary(*op, &lhs.ty, l, r)
            }
            Node::Scope(bindings, body) => {
                let args = bindings
                    .iter()
                    .map(|(_, v)| self.expr(v))
                    .collect::<Vec<_>>()
                    .join(", ");
                let params = bindings
                    .iter()
                    .map(|(n, _)| n.name(self.module))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("(({params}) => {})({args})", self.expr(body))
            }
        }
    }

    fn binary(&mut self, op: Binary, ty: &Ty, l: String, r: String) -> String {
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
            Eq | Ne if matches!(self.module.kind(*ty), TyKind::Named(n, _) if self.module.types[n].kind == Kind::Struct) =>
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
            Ok | Err => {
                let tag = if op == Ok { "ok" } else { "err" };
                format!("Object.freeze({{ tag: \"{tag}\", value: {args} }})")
            }
        }
    }
}

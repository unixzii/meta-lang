//! Resolve fields, calls, generic arguments and the small set of built-in operations.
use meta_ir::*;
use meta_syntax::{
    Result, Span,
    ast::{self, Argument, ExprKind as E},
};

use crate::{check::Checker, reference, types};

fn invoke(
    span: Span,
    ty: Ty,
    target: Target,
    receiver: Option<Expr>,
    args: Vec<Expr>,
    types: Vec<Ty>,
) -> Expr {
    Expr {
        span,
        ty,
        node: Node::Call {
            target,
            receiver: receiver.map(Box::new),
            args,
            types,
        },
    }
}

fn arity(span: Span, expected: usize, actual: usize) -> Result<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(span.error(format!("expected {expected} argument(s), found {actual}")))
    }
}

fn substitute_receiver(data: &Nominal, ty: &Ty) -> Substitution {
    data.generics
        .iter()
        .cloned()
        .zip(ty.args().into_iter().cloned())
        .collect()
}

// A concrete class need not have the same generic arity or parameter
// order as an interface it implements. Infer from the actual conformance.
fn infer(module: &Module, formal: &Ty, actual: &Ty, subst: &mut Substitution) {
    match formal {
        Ty::Param(n) => {
            subst.entry(n.clone()).or_insert_with(|| actual.clone());
        }
        Ty::Optional(inner) => infer(module, inner, actual.required(), subst),
        Ty::Named(n, _) if n != actual.name() => {
            if let Some(view) = module.interfaces(actual).iter().find(|v| v.name() == n) {
                infer(module, formal, view, subst);
            }
        }
        _ => {
            for (a, b) in formal.args().into_iter().zip(actual.args()) {
                infer(module, a, b, subst);
            }
        }
    }
}

impl Checker<'_> {
    pub fn member(&self, obj: &ast::Expr, field: &ast::Ident, span: Span) -> Result<Expr> {
        let name = &self.module.symbols[field.symbol];
        if let E::Name(n) = &obj.kind
            && !self.locals.contains_key(n)
            && let Some(data) = self.module.types.get(&self.module.symbols[*n])
            && data.kind == Kind::Enum
        {
            if !data.cases.iter().any(|c| c == name) {
                return Err(field.span.error("unknown enum case"));
            }
            return Ok(Expr {
                span,
                ty: data.ty(),
                node: Node::Case(name.to_owned()),
            });
        }
        let receiver = if self.initializing && matches!(obj.kind, E::This) {
            Expr {
                span: obj.span,
                node: Node::This,
                ty: self.owner.unwrap().ty(),
            }
        } else {
            self.expr(obj, None)?
        };
        let Ty::Named(n, _) = self.bound(&receiver.ty) else {
            return self.builtin_method(receiver, name, &[], span, true);
        };
        let (owner, instantiated) = self.declaring_type(self.bound(&receiver.ty), name, false);
        let f = owner
            .field(name)
            .ok_or_else(|| field.span.error(format!("unknown field '{name}' on '{n}'")))?;
        self.access(owner, &f.meta, field.span)?;
        let ty = f.ty.substitute(&substitute_receiver(owner, &instantiated));
        let owner = owner.name.text.clone();
        Ok(Expr {
            span,
            ty,
            node: Node::Field {
                receiver: Box::new(receiver),
                owner,
                name: name.to_owned(),
            },
        })
    }

    fn declaring_type(&self, ty: &Ty, name: &str, method: bool) -> (&Nominal, Ty) {
        let data = &self.module.types[ty.name()];
        let defines = |t: &Nominal| {
            if method {
                t.methods.contains_key(name)
            } else {
                t.field(name).is_some()
            }
        };
        if !defines(data) {
            if let Some(base) = &data.base
                && defines(&self.module.types[base])
            {
                return (&self.module.types[base], Ty::named(base));
            }
            if data.kind == Kind::Interface {
                for parent in self.module.interfaces(ty) {
                    let inherited = &self.module.types[parent.name()];
                    if defines(inherited) {
                        return (inherited, parent);
                    }
                }
            }
        }
        (data, ty.clone())
    }

    pub fn call(
        &self,
        callee: &ast::Expr,
        syntax: &[ast::Type],
        args: &[Argument],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        let types = syntax
            .iter()
            .map(|ty| types::value_type(self.module, self.generics, ty))
            .collect::<Result<Vec<_>>>()?;
        match &callee.kind {
            E::Name(name) => {
                let symbol = name;
                let name = &self.module.symbols[*symbol];
                if self.locals.contains_key(symbol) {
                    return Err(span.error(format!("'{name}' is not callable")));
                }
                if let Some(f) = self.module.functions.get(name) {
                    let expanded;
                    let params = if f.variadic {
                        expanded = vec![f.params[0].clone(); args.len()];
                        &expanded
                    } else {
                        &f.params
                    };
                    let mut seed = Substitution::new();
                    if types.is_empty()
                        && let Some(expected) = hint
                    {
                        infer(self.module, &f.result, expected, &mut seed);
                    }
                    let (subst, args) =
                        self.specialize(&f.generics, types, params, args, span, seed)?;
                    for (param, bound) in &f.bounds {
                        let actual = &subst[param];
                        let expected = bound.substitute(&subst);
                        if !crate::assignable(self.bound(actual), &expected, self.module) {
                            return Err(span.error(format!(
                                "type argument {actual} does not satisfy {param}: {expected}"
                            )));
                        }
                    }
                    let types = f.generics.iter().map(|n| subst[n].clone()).collect();
                    Ok(invoke(
                        span,
                        f.result.substitute(&subst),
                        Target::Function(f.id.clone()),
                        None,
                        args,
                        types,
                    ))
                } else if let Some(data) = self.module.types.get(name) {
                    self.construct(data, types, args, span, hint)
                } else {
                    self.builtin(name, types, args, span, hint)
                }
            }
            E::Member(obj, member) => {
                if !types.is_empty() {
                    return Err(span.error("methods do not take type arguments"));
                }
                if matches!(obj.kind, E::Super) && self.function.is_some_and(|f| f.inline) {
                    return Err(obj.span.error("super is unavailable in inline functions"));
                }
                let receiver = if matches!(obj.kind, E::Super) {
                    let base = self
                        .owner
                        .and_then(|t| t.base.as_ref())
                        .ok_or_else(|| obj.span.error("no base class in this context"))?;
                    Expr {
                        ty: Ty::named(base),
                        node: Node::Super,
                        span: obj.span,
                    }
                } else {
                    self.expr(obj, None)?
                };
                self.method(receiver, &self.module.symbols[member.symbol], args, span)
            }
            _ => Err(span.error("expected a function, method or type")),
        }
    }

    pub fn method(
        &self,
        receiver: Expr,
        name: &str,
        args: &[Argument],
        span: Span,
    ) -> Result<Expr> {
        let Ty::Named(n, _) = self.bound(&receiver.ty) else {
            return self.builtin_method(receiver, name, args, span, false);
        };
        let (owner, instantiated) = self.declaring_type(self.bound(&receiver.ty), name, true);
        let f = owner
            .methods
            .get(name)
            .ok_or_else(|| span.error(format!("unknown method '{name}' on '{n}'")))?;
        self.access(owner, &f.meta, span)?;
        if self.initializing && matches!(receiver.node, Node::This | Node::Super) {
            return Err(span.error("cannot call an instance method during initialization"));
        }
        let subst = substitute_receiver(owner, &instantiated);
        let args = self.arguments(args, &f.params, &subst, span)?;
        let types = owner.generics.iter().map(|n| subst[n].clone()).collect();
        Ok(invoke(
            span,
            f.result.substitute(&subst),
            Target::Function(f.id.clone()),
            Some(receiver),
            args,
            types,
        ))
    }

    fn construct(
        &self,
        data: &Nominal,
        types: Vec<Ty>,
        args: &[Argument],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        if data.kind == Kind::Interface {
            return Err(span.error("cannot construct an interface"));
        }
        if data.kind == Kind::Enum {
            return Err(span.error("use an enum case to construct an enum"));
        }
        let fields;
        let params = if let Some(f) = data.constructor() {
            self.access(data, &f.meta, span)?;
            &f.params
        } else if data.meta.external {
            return Err(span.error("external type has no declared initializer"));
        } else {
            fields = if data.kind == Kind::Struct {
                data.fields
                    .iter()
                    .map(|f| Param {
                        name: f.name.clone(),
                        ty: f.ty.clone(),
                    })
                    .collect()
            } else {
                Vec::new()
            };
            &fields
        };
        let mut seed = Substitution::new();
        if types.is_empty()
            && let Some(ty) = hint
            && ty.required().name() == data.name.text
        {
            infer(self.module, &data.ty(), ty.required(), &mut seed);
        }
        let (subst, args) = self.specialize(&data.generics, types, params, args, span, seed)?;
        Ok(invoke(
            span,
            data.ty().substitute(&subst),
            Target::Construct,
            None,
            args,
            vec![],
        ))
    }

    fn specialize(
        &self,
        generics: &[String],
        types: Vec<Ty>,
        params: &[Param],
        args: &[Argument],
        span: Span,
        mut subst: Substitution,
    ) -> Result<(Substitution, Vec<Expr>)> {
        arity(span, params.len(), args.len())?;
        if !types.is_empty() {
            if types.len() != generics.len() {
                return Err(span.error("wrong number of type arguments"));
            }
            subst.extend(generics.iter().cloned().zip(types));
        }
        // Cache arguments checked for inference. Rechecking nested generic calls
        // from scratch at each level would cost exponential time.
        let mut cached = vec![None; args.len()];
        for (index, (param, arg)) in params.iter().zip(args).enumerate() {
            if let Some(label) = &arg.label
                && self.module.symbols[label.symbol] != param.name.text
            {
                return Err(label
                    .span
                    .error(format!("expected argument label '{}'", param.name.text)));
            }
            if !matches!(arg.value.kind, E::Null)
                && generics
                    .iter()
                    .any(|n| !subst.contains_key(n) && param.ty.contains_param(n))
            {
                let actual = self.expr(&arg.value, None)?;
                if actual.ty == Ty::Unit {
                    return Err(actual.span.error("cannot infer a type argument from Unit"));
                }
                infer(self.module, &param.ty, &actual.ty, &mut subst);
                cached[index] = Some(actual);
            }
        }
        for name in generics {
            if !subst.contains_key(name) {
                return Err(span.error(format!("cannot infer type argument '{name}'")));
            }
        }
        let values = params
            .iter()
            .zip(args)
            .zip(cached)
            .map(|((param, arg), actual)| {
                let expected = param.ty.substitute(&subst);
                if let Some(value) = actual {
                    self.coerce(value, &expected)
                } else {
                    self.expected(&arg.value, &expected)
                }
            })
            .collect::<Result<_>>()?;
        Ok((subst, values))
    }

    pub fn arguments(
        &self,
        args: &[Argument],
        params: &[Param],
        subst: &Substitution,
        span: Span,
    ) -> Result<Vec<Expr>> {
        arity(span, params.len(), args.len())?;
        args.iter()
            .zip(params)
            .map(|(arg, param)| {
                if let Some(label) = &arg.label
                    && self.module.symbols[label.symbol] != param.name.text
                {
                    return Err(label
                        .span
                        .error(format!("expected argument label '{}'", param.name.text)));
                }
                self.expected(&arg.value, &param.ty.substitute(subst))
            })
            .collect()
    }

    fn builtin(
        &self,
        name: &str,
        types: Vec<Ty>,
        args: &[Argument],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        use Builtin::*;
        use std::result::Result::{Err, Ok};
        if !types.is_empty() {
            return Err(span.error("unexpected type arguments"));
        }
        let (op, ty, args) = match name {
            "min" | "max" => {
                arity(span, 2, args.len())?;
                let x = self.expr(&args[0].value, hint)?;
                if !x.ty.numeric() {
                    return Err(span.error("expected numeric arguments"));
                }
                let y = self.expected(&args[1].value, &x.ty)?;
                (
                    if name == "min" { Min } else { Max },
                    x.ty.clone(),
                    vec![x, y],
                )
            }
            "Float64" => {
                arity(span, 1, args.len())?;
                (
                    ToFloat,
                    Ty::F64,
                    vec![self.expected(&args[0].value, &Ty::I32)?],
                )
            }
            "sameIdentity" => {
                arity(span, 2, args.len())?;
                let a = self.expr(&args[0].value, None)?;
                let b = self.expr(&args[1].value, None)?;
                if !reference(&a.ty, self.module)
                    || !(crate::assignable(&a.ty, &b.ty, self.module)
                        || crate::assignable(&b.ty, &a.ty, self.module))
                {
                    return Err(span.error("sameIdentity expects compatible references"));
                }
                (SameIdentity, Ty::Bool, vec![a, b])
            }
            "ok" | "err" => {
                arity(span, 1, args.len())?;
                let Some(ty @ Ty::Result(good, bad)) = hint.map(Ty::required) else {
                    return Err(span.error("expected a contextual Result type"));
                };
                let (op, arg) = if name == "ok" {
                    (Builtin::Ok, good)
                } else {
                    (Builtin::Err, bad)
                };
                (op, ty.clone(), vec![self.expected(&args[0].value, arg)?])
            }
            _ => return Err(span.error(format!("unknown function or type '{name}'"))),
        };
        Ok(invoke(span, ty, Target::Builtin(op), None, args, vec![]))
    }

    pub fn builtin_method(
        &self,
        receiver: Expr,
        name: &str,
        args: &[Argument],
        span: Span,
        property: bool,
    ) -> Result<Expr> {
        use Builtin::*;
        use std::result::Result::{Err, Ok};
        let (op, result, params) = match (&receiver.ty, name, property) {
            (Ty::Text, "isEmpty", true) => (IsEmpty, Ty::Bool, vec![]),
            (Ty::Text, "scalarCount", true) => (ScalarCount, Ty::I32, vec![]),
            (Ty::Text, "utf8Count", true) => (Utf8Count, Ty::I32, vec![]),
            (Ty::Text, "startsWith", false) => (StartsWith, Ty::Bool, vec![Ty::Text]),
            (Ty::Text, "endsWith", false) => (EndsWith, Ty::Bool, vec![Ty::Text]),
            (Ty::Text, "contains", false) => (Contains, Ty::Bool, vec![Ty::Text]),
            (Ty::Text, "sliceScalars", false) => (SliceScalars, Ty::Text, vec![Ty::I32, Ty::I32]),
            _ => {
                return Err(span.error(format!(
                    "'{}' has no such {} '{name}'",
                    receiver.ty,
                    if property { "property" } else { "method" }
                )));
            }
        };
        arity(span, params.len(), args.len())?;
        let args = args
            .iter()
            .zip(params)
            .map(|(a, ty)| self.expected(&a.value, &ty))
            .collect::<Result<_>>()?;
        Ok(invoke(
            span,
            result,
            Target::Builtin(op),
            Some(receiver),
            args,
            vec![],
        ))
    }
}

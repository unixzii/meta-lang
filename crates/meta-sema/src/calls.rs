//! Resolve fields, calls, generic arguments and the small set of built-in operations.
use meta_ir::*;
use meta_syntax::{
    Result, Span,
    ast::{self, Argument, ExprKind as E},
};

use crate::{check::Checker, reference, types};

impl Checker<'_> {
    fn invoke(
        &self,
        span: Span,
        ty: Ty,
        target: Target,
        receiver: Option<Expr>,
        args: Vec<Expr>,
        types: Vec<Ty>,
    ) -> Expr {
        let mut pool = self.pool.borrow_mut();
        let awaited = match &target {
            Target::Function(id) => {
                let f = self.module.function(id);
                pool.needs_inline |= f.inline;
                f.is_async
            }
            Target::Indirect => matches!(
                self.module.kind(receiver.as_ref().unwrap().ty),
                TyKind::Function(sig) if sig.is_async
            ),
            _ => false,
        };
        Expr {
            span,
            ty,
            node: Node::Call {
                awaited,
                target,
                receiver: receiver.map(|r| pool.nodes.alloc(r)),
                args: pool.nodes.list(args),
                types: pool.types.list(types),
            },
        }
    }
}

/// Borrow signatures during specialization. Memberwise initializers and
/// variadic calls need no temporary parameter list or cloned names.
#[derive(Clone, Copy)]
enum Parameters<'a> {
    Fixed(&'a [Param]),
    Repeated(&'a Param, usize),
    Fields(&'a [Field]),
    Payload(&'a [Payload]),
}

impl<'a> Parameters<'a> {
    fn iter(self) -> impl ExactSizeIterator<Item = (&'a str, Ty)> {
        let count = match self {
            Self::Fixed(p) => p.len(),
            Self::Repeated(_, n) => n,
            Self::Fields(f) => f.len(),
            Self::Payload(f) => f.len(),
        };
        (0..count).map(move |i| match self {
            Self::Fixed(p) => (p[i].name.text.as_str(), p[i].ty),
            Self::Repeated(p, _) => (p.name.text.as_str(), p.ty),
            Self::Fields(f) => (f[i].name.text.as_str(), f[i].ty),
            Self::Payload(f) => (f[i].label.as_deref().unwrap_or_default(), f[i].ty),
        })
    }
}

fn arity(span: Span, expected: usize, actual: usize) -> Result<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(span.error(format!("expected {expected} argument(s), found {actual}")))
    }
}

fn substitute_receiver(module: &Module, data: &Nominal, ty: &Ty) -> Substitution {
    data.type_params
        .iter()
        .cloned()
        .zip(module.args(*ty).iter().copied())
        .collect()
}

// A concrete class need not have the same generic arity or parameter
// order as an interface it implements. Infer from the actual conformance.
fn infer(module: &Module, formal: &Ty, actual: &Ty, subst: &mut Substitution) {
    match module.kind(*formal) {
        TyKind::Param(_) => {
            subst.entry(*formal).or_insert(*actual);
        }
        TyKind::Optional(inner) => infer(module, &inner, &module.tcx.required(*actual), subst),
        TyKind::Named(n, _) if n != module.name(*actual) => {
            if let Some(view) = module
                .interfaces(actual)
                .iter()
                .find(|v| module.name(**v) == n)
            {
                infer(module, formal, view, subst);
            }
        }
        _ => {
            for (a, b) in module.args(*formal).iter().zip(module.args(*actual).iter()) {
                infer(module, a, b, subst);
            }
        }
    }
}

impl Checker<'_> {
    pub fn enum_owner(&self, obj: ast::ExprId) -> Option<(&Nominal, &[ast::Type])> {
        let (symbol, args) = match self.tree.exprs[obj].kind {
            E::Name(n) => (n, &[][..]),
            E::Specialized(n, types) => (n, &self.tree.types[types]),
            _ => return None,
        };
        let data = self.module.types.get(&self.module.symbols[symbol])?;
        (data.kind == Kind::Enum && !self.locals.contains_key(&symbol)).then_some((data, args))
    }

    pub fn enum_case(
        &self,
        owner: Option<(&Nominal, &[ast::Type])>,
        name: &ast::Ident,
        arguments: Option<&[Argument]>,
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        let context = hint.map(|t| self.module.tcx.required(*t));
        let (data, syntax) = if let Some(owner) = owner {
            owner
        } else if let Some(ty) = context
            && let TyKind::Named(n, _) = self.module.kind(ty)
            && self.module.types[n].kind == Kind::Enum
        {
            (&self.module.types[n], &[][..])
        } else {
            return Err(span.error("a leading-dot case requires an expected enum type"));
        };
        let text = &self.module.symbols[name.symbol];
        let Some((index, case)) = data
            .cases
            .iter()
            .enumerate()
            .find(|(_, c)| c.name.text == text)
        else {
            return Err(name
                .span
                .error(format!("unknown enum case '{}.{text}'", data.name.text)));
        };
        if arguments.is_some() && case.fields.is_empty() {
            return Err(span.error("omit parentheses for a case without associated values"));
        }
        let types = syntax
            .iter()
            .map(|t| types::resolve(self.module, self.generics, t))
            .collect::<Result<Vec<_>>>()?;
        let mut seed = Substitution::new();
        if types.is_empty()
            && let Some(ty) = context
            && self.module.name(ty) == data.name.text
        {
            infer(self.module, &data.ty, &ty, &mut seed);
        }
        let (subst, values) = self.specialize(
            &data.type_params,
            types,
            Parameters::Payload(&case.fields),
            arguments.unwrap_or_default(),
            span,
            seed,
        )?;
        Ok(self.invoke(
            span,
            self.module.tcx.substitute(data.ty, &subst),
            Target::Case(index),
            None,
            values,
            vec![],
        ))
    }

    pub fn member(
        &self,
        obj: &ast::ExprId,
        field: &ast::Ident,
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        if let Some(owner) = self.enum_owner(*obj) {
            return self.enum_case(Some(owner), field, None, span, hint);
        }
        let receiver = if self.initializing
            && !self.in_closure
            && matches!(self.tree.exprs[*obj].kind, E::This)
        {
            Expr {
                span: self.tree.exprs[*obj].span,
                node: Node::This,
                ty: self.owner.unwrap().ty,
            }
        } else {
            self.expr(obj, None)?
        };
        self.field(receiver, field, span)
    }

    fn field(&self, receiver: Expr, field: &ast::Ident, span: Span) -> Result<Expr> {
        let name = &self.module.symbols[field.symbol];
        let TyKind::Named(n, _) = self.module.kind(*self.bound(&receiver.ty)) else {
            return self.builtin_method(receiver, name, &[], span, true);
        };
        let (owner, instantiated) = self.declaring_type(self.bound(&receiver.ty), name, false);
        let f = owner
            .field(name)
            .ok_or_else(|| field.span.error(format!("unknown field '{name}' on '{n}'")))?;
        self.access(owner, &f.meta, field.span)?;
        let ty = self.module.tcx.substitute(
            f.ty,
            &substitute_receiver(self.module, owner, &instantiated),
        );
        let owner = self.module.symbols.lookup(&owner.name.text).unwrap();
        Ok(Expr {
            span,
            ty,
            node: Node::Field {
                receiver: self.alloc(receiver),
                owner,
                name: field.symbol,
            },
        })
    }

    fn declaring_type(&self, ty: &Ty, name: &str, method: bool) -> (&Nominal, Ty) {
        let data = &self.module.types[self.module.name(*ty)];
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
                return (&self.module.types[base], self.module.types[base].ty);
            }
            if data.kind == Kind::Interface {
                for parent in self.module.interfaces(ty) {
                    let inherited = &self.module.types[self.module.name(parent)];
                    if defines(inherited) {
                        return (inherited, parent);
                    }
                }
            }
        }
        (data, *ty)
    }

    pub fn call_expression(
        &self,
        expr: &ast::Expr,
        hint: Option<&Ty>,
        awaited: bool,
    ) -> Result<Expr> {
        let E::Call {
            callee,
            args,
            types,
        } = &expr.kind
        else {
            return Err(expr.span.error("await requires an async call"));
        };
        let call = self.call(
            callee,
            &self.tree.types[*types],
            &self.tree.arguments[*args],
            expr.span,
            hint,
        )?;
        match (&call.node, awaited) {
            (Node::Call { awaited: true, .. }, false) => {
                Err(expr.span.error("async call requires await"))
            }
            (Node::Call { awaited: false, .. }, true) => {
                Err(expr.span.error("cannot await a synchronous call"))
            }
            _ => Ok(call),
        }
    }

    fn call(
        &self,
        callee: &ast::ExprId,
        syntax: &[ast::Type],
        args: &[Argument],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        let types = syntax
            .iter()
            .map(|ty| types::resolve(self.module, self.generics, ty))
            .collect::<Result<Vec<_>>>()?;
        match &self.tree.exprs[*callee].kind {
            E::Name(name) => {
                let symbol = name;
                let name = &self.module.symbols[*symbol];
                if self.locals.contains_key(symbol) {
                    return self.indirect(self.expr(callee, None)?, &types, args, span);
                }
                if let Some(f) = self.module.functions.get(name) {
                    let params = if f.variadic {
                        Parameters::Repeated(&f.params[0], args.len())
                    } else {
                        Parameters::Fixed(&f.params)
                    };
                    let mut seed = Substitution::new();
                    if types.is_empty()
                        && let Some(expected) = hint
                    {
                        infer(self.module, &f.result, expected, &mut seed);
                    }
                    let (subst, args) =
                        self.specialize(&f.type_params, types, params, args, span, seed)?;
                    for (param, bound) in &f.bounds {
                        let index = f.generics.iter().position(|n| n == param).unwrap();
                        let actual = &subst[&f.type_params[index]];
                        let expected = self.module.tcx.substitute(*bound, &subst);
                        if !crate::assignable(self.bound(actual), &expected, self.module) {
                            return Err(span.error(format!(
                                "type argument {} does not satisfy {param}: {}",
                                self.module.describe(*actual),
                                self.module.describe(expected)
                            )));
                        }
                    }
                    let types = f.type_params.iter().map(|n| subst[n]).collect();
                    Ok(self.invoke(
                        span,
                        self.module.tcx.substitute(f.result, &subst),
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
            E::ImplicitCase(name) => self.enum_case(None, name, Some(args), span, hint),
            E::Member(obj, member) => {
                if !types.is_empty() {
                    return Err(span.error("methods do not take type arguments"));
                }
                if let Some(owner) = self.enum_owner(*obj) {
                    return self.enum_case(Some(owner), member, Some(args), span, hint);
                }
                if matches!(self.tree.exprs[*obj].kind, E::Super)
                    && self.function.is_some_and(|f| f.inline)
                {
                    return Err(self.tree.exprs[*obj]
                        .span
                        .error("super is unavailable in inline functions"));
                }
                let receiver = if matches!(self.tree.exprs[*obj].kind, E::Super) {
                    if self.in_closure {
                        return Err(span.error("super is unavailable inside closures"));
                    }
                    let base = self.owner.and_then(|t| t.base.as_ref()).ok_or_else(|| {
                        self.tree.exprs[*obj]
                            .span
                            .error("no base class in this context")
                    })?;
                    Expr {
                        ty: self.module.types[base].ty,
                        node: Node::Super,
                        span: self.tree.exprs[*obj].span,
                    }
                } else {
                    self.expr(obj, None)?
                };
                let name = &self.module.symbols[member.symbol];
                let ty = self.bound(&receiver.ty);
                if matches!(self.module.kind(*ty), TyKind::Named(..))
                    && self.declaring_type(ty, name, false).0.field(name).is_some()
                {
                    let value = self.field(receiver, member, span)?;
                    return self.indirect(value, &types, args, span);
                }
                self.method(receiver, name, args, span)
            }
            _ => self.indirect(self.expr(callee, None)?, &types, args, span),
        }
    }

    fn indirect(&self, callee: Expr, types: &[Ty], args: &[Argument], span: Span) -> Result<Expr> {
        if !types.is_empty() {
            return Err(span.error("function values do not take type arguments"));
        }
        let TyKind::Function(sig) = self.module.kind(callee.ty) else {
            return Err(callee.span.error(format!(
                "'{}' is not callable",
                self.module.describe(callee.ty)
            )));
        };
        arity(span, sig.params().len(), args.len())?;
        let values = args
            .iter()
            .zip(sig.params())
            .map(|(arg, ty)| {
                if let Some(label) = arg.label {
                    return Err(label
                        .span
                        .error("function values take positional arguments"));
                }
                self.expected(&arg.value, ty)
            })
            .collect::<Result<_>>()?;
        Ok(self.invoke(
            span,
            sig.result(),
            Target::Indirect,
            Some(callee),
            values,
            vec![],
        ))
    }

    /// Subscripts and iteration have no syntax for a suspension point.
    pub fn implicit_method(
        &self,
        receiver: Expr,
        name: &str,
        args: &[Argument],
        span: Span,
    ) -> Result<Expr> {
        let call = self.method(receiver, name, args, span)?;
        if matches!(call.node, Node::Call { awaited: true, .. }) {
            return Err(span.error(format!("implicit call to '{name}' must be synchronous")));
        }
        Ok(call)
    }

    fn method(&self, receiver: Expr, name: &str, args: &[Argument], span: Span) -> Result<Expr> {
        let TyKind::Named(n, _) = self.module.kind(*self.bound(&receiver.ty)) else {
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
        let subst = substitute_receiver(self.module, owner, &instantiated);
        let args = self.arguments(args, &f.params, &subst, span)?;
        let types = owner.type_params.iter().map(|n| subst[n]).collect();
        Ok(self.invoke(
            span,
            self.module.tcx.substitute(f.result, &subst),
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
        let params = if let Some(f) = data.constructor() {
            self.access(data, &f.meta, span)?;
            Parameters::Fixed(&f.params)
        } else if data.meta.external {
            return Err(span.error("external type has no declared initializer"));
        } else if data.kind == Kind::Struct {
            Parameters::Fields(&data.fields)
        } else {
            Parameters::Fixed(&[])
        };
        let mut seed = Substitution::new();
        if types.is_empty()
            && let Some(ty) = hint
            && self.module.name(self.module.tcx.required(*ty)) == data.name.text
        {
            infer(
                self.module,
                &data.ty,
                &self.module.tcx.required(*ty),
                &mut seed,
            );
        }
        let (subst, args) = self.specialize(&data.type_params, types, params, args, span, seed)?;
        Ok(self.invoke(
            span,
            self.module.tcx.substitute(data.ty, &subst),
            Target::Construct,
            None,
            args,
            vec![],
        ))
    }

    fn specialize(
        &self,
        generics: &[Ty],
        types: Vec<Ty>,
        params: Parameters<'_>,
        args: &[Argument],
        span: Span,
        mut subst: Substitution,
    ) -> Result<(Substitution, Vec<Expr>)> {
        arity(span, params.iter().len(), args.len())?;
        if !types.is_empty() {
            if types.len() != generics.len() {
                return Err(span.error("wrong number of type arguments"));
            }
            subst.extend(generics.iter().cloned().zip(types));
        }
        if generics.iter().all(|n| subst.contains_key(n)) {
            let values = params
                .iter()
                .zip(args)
                .map(|((name, ty), arg)| {
                    self.check_label(arg, name)?;
                    self.expected(&arg.value, &self.module.tcx.substitute(ty, &subst))
                })
                .collect::<Result<_>>()?;
            return Ok((subst, values));
        }
        // Cache arguments checked for inference. Rechecking nested generic calls
        // from scratch at each level would cost exponential time.
        let mut cached = vec![None; args.len()];
        for (index, ((name, ty), arg)) in params.iter().zip(args).enumerate() {
            self.check_label(arg, name)?;
            if !matches!(self.tree.exprs[arg.value].kind, E::Null | E::Closure(_))
                && generics
                    .iter()
                    .any(|n| !subst.contains_key(n) && self.module.tcx.contains(ty, *n))
            {
                let actual = self.expr(&arg.value, None)?;
                infer(self.module, &ty, &actual.ty, &mut subst);
                cached[index] = Some(actual);
            }
        }
        // Other arguments can constrain closure inputs regardless of their
        // position. Infer a remaining generic result from the closure body.
        for (index, ((_, ty), arg)) in params.iter().zip(args).enumerate() {
            let E::Closure(id) = self.tree.exprs[arg.value].kind else {
                continue;
            };
            let unresolved = |ty| {
                generics
                    .iter()
                    .any(|n| !subst.contains_key(n) && self.module.tcx.contains(ty, *n))
            };
            if !unresolved(ty) {
                continue;
            }
            let syntax = &self.tree.closures[id];
            let actual =
                if let TyKind::Function(sig) = self.module.kind(self.module.tcx.required(ty)) {
                    let inputs = sig
                        .params()
                        .iter()
                        .map(|t| self.module.tcx.substitute(*t, &subst))
                        .collect::<Vec<_>>();
                    let known = !sig.params().iter().any(|t| unresolved(*t));
                    let result = (!unresolved(sig.result()))
                        .then(|| self.module.tcx.substitute(sig.result(), &subst));
                    self.closure(
                        syntax,
                        self.tree.exprs[arg.value].span,
                        known.then_some(&inputs),
                        result,
                        sig.is_async,
                    )?
                } else {
                    self.expr(&arg.value, None)?
                };
            infer(self.module, &ty, &actual.ty, &mut subst);
            cached[index] = Some(actual);
        }
        for name in generics {
            if !subst.contains_key(name) {
                return Err(span.error(format!(
                    "cannot infer type argument '{}'",
                    self.module.name(*name)
                )));
            }
        }
        let values = params
            .iter()
            .zip(args)
            .zip(cached)
            .map(|(((_, ty), arg), actual)| {
                let expected = self.module.tcx.substitute(ty, &subst);
                if let Some(value) = actual {
                    self.coerce(value, &expected)
                } else {
                    self.expected(&arg.value, &expected)
                }
            })
            .collect::<Result<_>>()?;
        Ok((subst, values))
    }

    fn check_label(&self, arg: &Argument, name: &str) -> Result<()> {
        if let Some(label) = &arg.label
            && &self.module.symbols[label.symbol] != name
        {
            if name.is_empty() {
                return Err(label
                    .span
                    .error("anonymous associated values take positional arguments"));
            }
            return Err(label
                .span
                .error(format!("expected argument label '{name}'")));
        }
        Ok(())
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
                self.check_label(arg, &param.name.text)?;
                self.expected(&arg.value, &self.module.tcx.substitute(param.ty, subst))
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
                (if name == "min" { Min } else { Max }, x.ty, vec![x, y])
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
                (SameIdentity, Ty::BOOL, vec![a, b])
            }
            "ok" | "err" => {
                arity(span, 1, args.len())?;
                let Some((ty, TyKind::Result(good, bad))) = hint
                    .map(|ty| self.module.tcx.required(*ty))
                    .map(|ty| (ty, self.module.kind(ty)))
                else {
                    return Err(span.error("expected a contextual Result type"));
                };
                let (op, arg) = if name == "ok" {
                    (Builtin::Ok, good)
                } else {
                    (Builtin::Err, bad)
                };
                (op, ty, vec![self.expected(&args[0].value, &arg)?])
            }
            _ => return Err(span.error(format!("unknown function or type '{name}'"))),
        };
        Ok(self.invoke(span, ty, Target::Builtin(op), None, args, vec![]))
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
        if matches!(self.module.kind(receiver.ty), TyKind::Optional(_)) {
            return Err(span.error(format!(
                "unwrap '{}' with if let before using '{name}'",
                self.module.describe(receiver.ty)
            )));
        }
        let (op, result, params) = match (receiver.ty, name, property) {
            (Ty::TEXT, "isEmpty", true) => (IsEmpty, Ty::BOOL, vec![]),
            (Ty::TEXT, "scalarCount", true) => (ScalarCount, Ty::I32, vec![]),
            (Ty::TEXT, "utf8Count", true) => (Utf8Count, Ty::I32, vec![]),
            (Ty::TEXT, "startsWith", false) => (StartsWith, Ty::BOOL, vec![Ty::TEXT]),
            (Ty::TEXT, "endsWith", false) => (EndsWith, Ty::BOOL, vec![Ty::TEXT]),
            (Ty::TEXT, "contains", false) => (Contains, Ty::BOOL, vec![Ty::TEXT]),
            (Ty::TEXT, "sliceScalars", false) => (SliceScalars, Ty::TEXT, vec![Ty::I32, Ty::I32]),
            _ => {
                return Err(span.error(format!(
                    "'{}' has no such {} '{name}'",
                    self.module.describe(receiver.ty),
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
        Ok(self.invoke(
            span,
            result,
            Target::Builtin(op),
            Some(receiver),
            args,
            vec![],
        ))
    }
}

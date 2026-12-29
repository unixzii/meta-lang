//! Resolve declaration identities, instantiate signatures and lower calls.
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
    Fixed(&'a Function),
    Repeated(&'a Param, usize),
    Fields(&'a [Field]),
    Payload(&'a [Payload]),
}

impl<'a> Parameters<'a> {
    fn iter(self) -> impl ExactSizeIterator<Item = (&'a str, Ty)> {
        let count = match self {
            Self::Fixed(f) => f.params.len(),
            Self::Repeated(_, n) => n,
            Self::Fields(f) => f.len(),
            Self::Payload(f) => f.len(),
        };
        (0..count).map(move |i| match self {
            Self::Fixed(f) => (f.params[i].name.text.as_str(), f.params[i].ty),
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

// A concrete type need not have the same generic arity or parameter
// order as an interface it implements. Infer from the actual conformance.
pub(crate) fn infer(module: &Module, formal: &Ty, actual: &Ty, subst: &mut Substitution) {
    match module.kind(*formal) {
        TyKind::Param(_) => {
            subst.entry(*formal).or_insert(*actual);
        }
        TyKind::Optional(inner) => infer(module, &inner, &module.tcx.required(*actual), subst),
        TyKind::Named(n, _) if !matches!(module.kind(*actual), TyKind::Named(m, _) if n == m) => {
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

// An optional result context can lift a concrete call result. A parameter
// constrained by interfaces must be inferred from the payload in that case.
pub(crate) fn infer_result(module: &Module, result: Ty, expected: Ty, subst: &mut Substitution) {
    let expected = match module.kind(result) {
        TyKind::Param(_) if module.bounds(result).is_empty() => expected,
        TyKind::Optional(_) => expected,
        _ => module.tcx.required(expected),
    };
    infer(module, &result, &expected, subst);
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
        if let E::Name(symbol) = self.tree.exprs[*obj].kind
            && !self.locals.contains_key(&symbol)
            && let Some(owner) = self.module.types.get(&self.module.symbols[symbol])
            && let Some(f) = owner
                .field(&self.module.symbols[field.symbol])
                .filter(|f| f.meta.is_static)
        {
            self.access(owner, &f.meta, span)?;
            return Ok(Expr {
                span,
                ty: f.ty,
                node: Node::StaticField {
                    owner: symbol,
                    name: field.symbol,
                },
            });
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
        let name = &self.module.symbols[field.symbol];
        if self.views(receiver.ty).into_iter().any(|v| {
            self.module.types[self.module.name(v)]
                .methods
                .get(name)
                .is_some_and(|f| f.meta.getter)
        }) {
            return self.method(receiver, name, &[], &[], hint, span);
        }
        self.field(receiver, field, span)
    }

    fn field(&self, receiver: Expr, field: &ast::Ident, span: Span) -> Result<Expr> {
        let name = &self.module.symbols[field.symbol];
        let (owner, instantiated, f) = self
            .declaring_field(receiver.ty, name)
            .ok_or_else(|| self.missing_member(receiver.ty, "field", name, field.span))?;
        self.access(owner, &f.meta, field.span)?;
        let ty = self
            .module
            .tcx
            .substitute(f.ty, &self.module.member_subst(instantiated, receiver.ty));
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

    pub(crate) fn views(&self, receiver: Ty) -> Vec<Ty> {
        if let Some(owner) = self.module.nominal(receiver) {
            let mut views = vec![receiver];
            if let Some(base) = &owner.base {
                views.push(self.module.types[base].ty);
            }
            views
        } else {
            self.module.interfaces(&receiver)
        }
    }

    fn missing_member(
        &self,
        receiver: Ty,
        kind: &str,
        name: &str,
        span: Span,
    ) -> meta_syntax::Diagnostic {
        let ty = self.module.describe(receiver);
        if matches!(self.module.kind(receiver), TyKind::Optional(_)) {
            span.error(format!("unwrap '{ty}' with if let before using '{name}'"))
        } else {
            span.error(format!("unknown {kind} '{name}' on '{ty}'"))
        }
    }

    fn declaring_field(&self, receiver: Ty, name: &str) -> Option<(&Nominal, Ty, &Field)> {
        self.views(receiver).into_iter().find_map(|view| {
            let data = self.module.nominal(view)?;
            data.field(name)
                .filter(|f| !f.meta.is_static)
                .map(|f| (data, view, f))
        })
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
                let group = self.module.functions.overloads(name);
                if !group.is_empty() {
                    let (f, subst, args) = if let [f] = group {
                        let params = if f.variadic {
                            Parameters::Repeated(&f.params[0], args.len())
                        } else {
                            Parameters::Fixed(f)
                        };
                        let mut seed = Substitution::new();
                        if types.is_empty()
                            && let Some(expected) = hint
                        {
                            infer_result(self.module, f.result, *expected, &mut seed);
                        }
                        let (subst, args) =
                            self.specialize(&f.type_params, types, params, args, span, seed)?;
                        self.check_bounds(f, &subst, span)?;
                        (f, subst, args)
                    } else {
                        let variants = group.iter().map(|f| (f, Substitution::new())).collect();
                        self.named_call(name, variants, args, &types, hint, span)?
                    };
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
                    if name != "sameIdentity" {
                        return Err(span.error(format!("unknown function or type '{name}'")));
                    }
                    arity(span, 0, types.len())?;
                    arity(span, 2, args.len())?;
                    let a = self.expr(&args[0].value, None)?;
                    let b = self.expr(&args[1].value, None)?;
                    if !reference(&a.ty, self.module)
                        || !(crate::assignable(&a.ty, &b.ty, self.module)
                            || crate::assignable(&b.ty, &a.ty, self.module))
                    {
                        return Err(span.error("sameIdentity expects compatible references"));
                    }
                    Ok(self.invoke(
                        span,
                        Ty::BOOL,
                        Target::SameIdentity,
                        None,
                        vec![a, b],
                        vec![],
                    ))
                }
            }
            E::ImplicitCase(name) => self.enum_case(None, name, Some(args), span, hint),
            E::Member(obj, member) => {
                if let Some(owner) = self.enum_owner(*obj) {
                    if !types.is_empty() {
                        return Err(span.error("put type arguments on the enum name"));
                    }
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
                if name == "copy"
                    && let Some(data) = self.module.nominal(receiver.ty)
                    && data.kind == Kind::Data
                    && !data.meta.host
                    && data.meta.intrinsic.is_none()
                {
                    arity(span, 0, types.len())?;
                    let mut indices = Vec::new();
                    let mut replacements = Vec::new();
                    let subst = self.module.member_subst(receiver.ty, receiver.ty);
                    for arg in args {
                        let label = arg
                            .label
                            .ok_or_else(|| span.error("copy requires labeled replacements"))?;
                        let name = &self.module.symbols[label.symbol];
                        let (index, field) = data
                            .fields
                            .iter()
                            .enumerate()
                            .find(|(_, f)| f.name.text == name)
                            .ok_or_else(|| {
                                label.span.error(format!("unknown stored field '{name}'"))
                            })?;
                        self.access(data, &field.meta, label.span)?;
                        if indices.contains(&index) {
                            return Err(label.span.error("duplicate replacement"));
                        }
                        indices.push(index);
                        replacements.push(
                            self.expected(
                                &arg.value,
                                &self.module.tcx.substitute(field.ty, &subst),
                            )?,
                        );
                    }
                    return Ok(self.invoke(
                        span,
                        receiver.ty,
                        Target::Copy(indices),
                        Some(receiver),
                        replacements,
                        vec![],
                    ));
                }
                if self.declaring_field(receiver.ty, name).is_some() {
                    let value = self.field(receiver, member, span)?;
                    return self.indirect(value, &types, args, span);
                }
                if self.views(receiver.ty).into_iter().any(|v| {
                    self.module.types[self.module.name(v)]
                        .methods
                        .get(name)
                        .is_some_and(|f| f.meta.getter)
                }) {
                    return Err(span.error("read a computed property without parentheses"));
                }
                self.method(receiver, name, args, &types, hint, span)
            }
            _ => self.indirect(self.expr(callee, None)?, &types, args, span),
        }
    }

    /// A bound such as C: Iterable<T> can determine T after C was inferred
    /// from a concrete argument, even if T does not occur in the inputs.
    pub(crate) fn infer_bounds(&self, f: &Function, subst: &mut Substitution) {
        loop {
            let before = subst.len();
            for &param in &f.type_params {
                if let Some(&actual) = subst.get(&param) {
                    for bound in self.module.bounds(param) {
                        infer(self.module, &bound, &actual, subst);
                    }
                }
            }
            if before == subst.len() {
                break;
            }
        }
    }

    pub(crate) fn check_bounds(
        &self,
        f: &Function,
        subst: &Substitution,
        span: Span,
    ) -> Result<()> {
        crate::bounds::check_arguments(self.module, &f.type_params, subst, span)
    }

    pub(crate) fn infer_signature(
        &self,
        f: &Function,
        generics: &[Ty],
        args: &[Argument],
        span: Span,
        seed: Substitution,
    ) -> Result<Substitution> {
        self.specialize(generics, vec![], Parameters::Fixed(f), args, span, seed)
            .map(|(subst, _)| subst)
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

    fn method(
        &self,
        receiver: Expr,
        name: &str,
        args: &[Argument],
        types: &[Ty],
        hint: Option<&Ty>,
        span: Span,
    ) -> Result<Expr> {
        let sources = self.views(receiver.ty);
        let Some(&ty) = sources.first() else {
            return Err(self.missing_member(receiver.ty, "method", name, span));
        };
        let n = self.module.name(ty);
        if self.initializing && matches!(receiver.node, Node::This | Node::Super) {
            return Err(span.error("cannot call an instance method during initialization"));
        }
        let owner = &self.module.types[n];
        let direct = owner.methods.overloads(name);
        let (f, subst, args) = if let [only] = direct
            && owner.base.is_none()
            && sources.len() == 1
        {
            self.access(owner, &only.meta, span)?;
            let mut subst = self.module.member_subst(ty, receiver.ty);
            if types.is_empty()
                && !only.type_params.is_empty()
                && let Some(expected) = hint
            {
                infer_result(self.module, only.result, *expected, &mut subst);
            }
            let (subst, args) = self.specialize(
                &only.type_params,
                types.to_vec(),
                Parameters::Fixed(only),
                args,
                span,
                subst,
            )?;
            self.check_bounds(only, &subst, span)?;
            (only, subst, args)
        } else {
            let mut variants = Vec::new();
            let mut hidden = None;
            for source in sources {
                let data = &self.module.types[self.module.name(source)];
                let subst = self.module.member_subst(source, receiver.ty);
                for f in data.methods.overloads(name) {
                    if source != ty && self.module.implementation(owner, f, &subst).is_some() {
                        continue;
                    }
                    if let Err(error) = self.access(data, &f.meta, span) {
                        hidden = Some(error);
                    } else {
                        variants.push((f, subst.clone()));
                    }
                }
            }
            if variants.is_empty() {
                return Err(hidden
                    .unwrap_or_else(|| span.error(format!("unknown method '{name}' on '{n}'"))));
            }
            self.named_call(name, variants, args, types, hint, span)?
        };
        self.check_mutation(&receiver, f)?;
        Ok(self.invoke_method(receiver, f, &subst, args, span))
    }

    pub(crate) fn invoke_method(
        &self,
        receiver: Expr,
        f: &Function,
        subst: &Substitution,
        args: Vec<Expr>,
        span: Span,
    ) -> Expr {
        let owner = &self.module.types[f.id.owner.as_ref().unwrap()];
        let types = owner
            .type_params
            .iter()
            .chain(&f.type_params)
            .map(|n| subst[n])
            .collect();
        self.invoke(
            span,
            self.module.tcx.substitute(f.result, subst),
            Target::Function(f.id.clone()),
            Some(receiver),
            args,
            types,
        )
    }

    fn construct(
        &self,
        data: &Nominal,
        types: Vec<Ty>,
        args: &[Argument],
        span: Span,
        hint: Option<&Ty>,
    ) -> Result<Expr> {
        if data.ty.numeric() {
            arity(span, 0, types.len())?;
            arity(span, 1, args.len())?;
            return self.convert(data.ty, &args[0], span);
        }
        if data.kind == Kind::Interface {
            return Err(span.error("cannot construct an interface"));
        }
        if data.kind == Kind::Enum {
            return Err(span.error("use an enum case to construct an enum"));
        }
        if data.methods.overloads(INIT).len() > 1 {
            let (init, subst, args) = self.initializer_call(data, args, &types, hint, span)?;
            return Ok(self.invoke(
                span,
                self.module.tcx.substitute(data.ty, &subst),
                Target::Construct(init.id.index),
                None,
                args,
                vec![],
            ));
        }
        let params = if let Some(f) = data.constructor() {
            self.access(data, &f.meta, span)?;
            Parameters::Fixed(f)
        } else if data.meta.host || data.meta.intrinsic.is_some() {
            return Err(span.error("bound type has no declared initializer"));
        } else if data.kind == Kind::Data {
            Parameters::Fields(&data.fields)
        } else {
            Parameters::Fields(&[])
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
            Target::Construct(0),
            None,
            args,
            vec![],
        ))
    }

    pub(crate) fn initializer_call<'a>(
        &self,
        data: &'a Nominal,
        args: &[Argument],
        types: &[Ty],
        hint: Option<&Ty>,
        span: Span,
    ) -> Result<(&'a Function, Substitution, Vec<Expr>)> {
        let variants = data
            .methods
            .overloads(INIT)
            .iter()
            .filter(|f| self.access(data, &f.meta, span).is_ok())
            .map(|f| (f, Substitution::new()))
            .collect::<Vec<_>>();
        if variants.is_empty() {
            return Err(span.error("initializer is not accessible here"));
        }
        self.named_call(&data.name.text, variants, args, types, hint, span)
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
            crate::bounds::check_arguments(self.module, generics, &subst, span)?;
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
        // A nonliteral use (or a decimal) determines the shared parameter
        // before an unconstrained integer literal supplies its default.
        for priority in 0..=2 {
            for (index, ((name, ty), arg)) in params.iter().zip(args).enumerate() {
                if self.literal_priority(arg.value) != priority {
                    continue;
                }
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
            if let Parameters::Fixed(f) = params {
                self.infer_bounds(f, &mut subst);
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
        if let Parameters::Fixed(f) = params {
            self.infer_bounds(f, &mut subst);
        }
        for name in generics {
            if !subst.contains_key(name) {
                return Err(span.error(format!(
                    "cannot infer type argument '{}'",
                    self.module.name(*name)
                )));
            }
        }
        crate::bounds::check_arguments(self.module, generics, &subst, span)?;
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

    pub(crate) fn literal_priority(&self, id: ast::ExprId) -> u8 {
        match self.tree.exprs[id].kind {
            E::Float(_) => 1,
            E::Integer(_) => 2,
            E::Unary(Unary::Negate, child) => self.literal_priority(child),
            _ => 0,
        }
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

    fn convert(&self, dest: Ty, arg: &Argument, span: Span) -> Result<Expr> {
        use Conversion::*;
        let intent = match arg.label.map(|label| &self.module.symbols[label.symbol]) {
            None => Cast,
            Some("exactly") => Exact,
            Some("truncating") => Truncating,
            Some("clamping") => Clamping,
            _ => return Err(span.error("expected exactly, truncating or clamping")),
        };
        let value = if intent == Cast && self.literal_fits(arg.value, dest) {
            self.expr(&arg.value, Some(&dest))?
        } else {
            // A checked conversion must see the original integer, including
            // low bits that a floating destination cannot represent.
            match self.expr(&arg.value, None) {
                Err(error) if self.is_literal(arg.value) => {
                    let source = [Ty::I64, Ty::U64]
                        .into_iter()
                        .find(|&ty| self.literal_fits(arg.value, ty))
                        .ok_or(error)?;
                    self.expr(&arg.value, Some(&source))?
                }
                result => result?,
            }
        };
        if !value.ty.numeric() {
            return Err(span.error("expected a numeric argument"));
        }
        if (intent == Cast && dest.integer() && !value.ty.integer())
            || (intent == Truncating && (!dest.integer() || !value.ty.floating()))
            || (intent == Clamping && !dest.integer())
        {
            return Err(span.error("expected an integer argument or a checked numeric conversion"));
        }
        let result = if matches!(intent, Exact | Truncating) {
            self.module.tcx.optional(dest)
        } else {
            dest
        };
        Ok(self.invoke(
            span,
            result,
            Target::Convert(intent),
            None,
            vec![value],
            vec![],
        ))
    }
}

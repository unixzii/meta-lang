//! Collect declarations and representation identities before resolving any
//! member. The signature pass contributes edges to a shared constraint graph.
mod registry;

use std::collections::{BTreeMap, BTreeSet};

use crate::bounds::Requirements;
use crate::types::*;
use meta_ir::*;
use meta_syntax::{
    Result,
    ast::{self, ItemKind},
};

enum Site<'a> {
    Type,
    Field(&'a ast::Field),
    Function(&'a ast::Function),
}

fn metadata(
    item: &ast::Modifiers,
    name: &Ident,
    target: &str,
    owner: Option<&Nominal>,
    site: Site<'_>,
) -> Result<Metadata> {
    check_spelling(&name.text, name.span)?;
    let span = name.span;
    let exported =
        item.export || owner.is_some_and(|o| o.meta.exported && item.access != Access::Private);
    let requirement = owner.is_some_and(|o| o.kind == Kind::Interface);
    let has_body = match site {
        Site::Function(f) => f.body.is_some(),
        Site::Field(f) => f.initial.is_some(),
        Site::Type => false,
    };
    if owner.is_some() && item.export {
        return Err(span.error("members inherit export from their declaring type"));
    }
    if owner.is_none() && (item.access != Access::Public || item.overriding || item.is_static) {
        return Err(span.error("member modifier on a top-level declaration"));
    }
    let mut meta = Metadata {
        exported,
        requirement,
        has_body,
        trusted: item.trusted,
        getter: item.getter,
        is_static: item.is_static,
        access: item.access,
        open: item.open,
        ..Default::default()
    };
    for attr in &item.attributes {
        let at = attr.name.span;
        match attr.name.text.as_str() {
            "jsName" => {
                if !matches!(site, Site::Function(_))
                    || !exported
                    || item.overriding
                    || !attr.options.is_empty()
                    || meta.js_name.is_some()
                {
                    return Err(at.error(
                        "expected one @jsName on an exported function, method or initializer",
                    ));
                }
                meta.js_name = Some(attr.value.text.clone());
            }
            "operator" => {
                let arity = match site {
                    Site::Function(f) if owner.is_some() && !f.initializer && !item.is_static => {
                        f.params.len()
                    }
                    _ => return Err(at.error("@operator requires an instance method")),
                };
                if meta.operator.is_some() {
                    return Err(at.error("duplicate @operator binding"));
                }
                if item.is_async {
                    return Err(at.error("operator methods must be synchronous"));
                }
                if !attr.options.is_empty() {
                    return Err(at.error("@operator accepts only an operator spelling"));
                }
                meta.operator =
                    Some(Operator::lookup(&attr.value.text, arity).ok_or_else(|| {
                        attr.value.span.error(format!(
                            "unsupported operator '{}' with {arity} explicit parameter(s)",
                            attr.value.text
                        ))
                    })?);
            }
            "native" => {
                if meta.native.is_some() {
                    return Err(at.error("duplicate @native binding"));
                }
                if has_body || requirement {
                    return Err(at.error(
                        "@native cannot be combined with a Meta body or interface requirement",
                    ));
                }
                if owner.is_some_and(|o| !o.meta.host) {
                    return Err(at.error("a @native member requires a native type"));
                }
                let mut keys = BTreeSet::new();
                for (key, _) in &attr.options {
                    if !keys.insert(&key.text) {
                        return Err(key.span.error("duplicate @native option"));
                    }
                }
                meta.native = Some(attr.clone());
            }
            "intrinsic" | "literal" if !item.trusted => {
                return Err(at.error(format!(
                    "@{} is reserved for the embedded standard library",
                    attr.name.text
                )));
            }
            "intrinsic" => {
                if meta.intrinsic.is_some() || !attr.options.is_empty() || requirement {
                    return Err(at.error("expected one @intrinsic implementation"));
                }
                meta.intrinsic_span = Some(at);
                meta.intrinsic = Some(Intrinsic::parse(&attr.value.text).ok_or_else(|| {
                    attr.value
                        .span
                        .error(format!("unknown intrinsic '{}'", attr.value.text))
                })?);
            }
            "literal" if matches!(site, Site::Type) => meta.literals.push(attr.clone()),
            _ => return Err(at.error(format!("unsupported attribute '@{}'", attr.name.text))),
        }
    }
    if item.inactive_native && meta.native.is_none() {
        return Err(span.error(format!(
            "missing @native binding for '{}' on target '{target}'",
            name.text
        )));
    }
    meta.host = meta.native.is_some() || (!has_body && owner.is_some_and(|o| o.meta.host));
    if meta.host && meta.intrinsic.is_some() {
        return Err(span.error("conflicting @native and @intrinsic implementations"));
    }
    if meta.host && item.export {
        return Err(span.error("native declarations already belong to the host"));
    }
    if item.open && (!meta.host || item.access == Access::Private) {
        return Err(span.error("only non-private native classes and methods can be open"));
    }
    if item.inline && (meta.host || item.overriding) {
        return Err(span.error("an inline function cannot be native or override a method"));
    }
    if matches!(site, Site::Function(_))
        && !has_body
        && !requirement
        && !meta.host
        && meta.intrinsic.is_none()
    {
        return Err(
            span.error("a bodyless function requires a binding or an interface requirement")
        );
    }
    if requirement && (has_body || item.is_static) {
        return Err(span.error("an interface requires public instance member signatures"));
    }
    Ok(meta)
}

pub fn collect(items: &[ast::Declaration], symbols: Interner, target: &str) -> Result<Module> {
    let mut module = Module {
        symbols,
        ..Default::default()
    };
    module.symbols.intern("Self");
    let mut registered = BTreeSet::new();
    let mut names = BTreeMap::new();
    for item in items {
        let text = &module.symbols[item.name.symbol];
        let function = matches!(item.kind, ItemKind::Function(_));
        if builtin(text)
            || names
                .insert(item.name.symbol, function)
                .is_some_and(|old| !old || !function)
        {
            return Err(item
                .name
                .span
                .error(format!("duplicate or reserved declaration '{text}'")));
        }
        if function {
            continue;
        }
        let name = item.name.spelling(&module.symbols);
        let meta = metadata(&item.modifiers, &name, target, None, Site::Type)?;
        if meta.js_name.is_some() {
            return Err(name
                .span
                .error("@jsName requires a function, method or initializer"));
        }
        let kind = match &item.kind {
            ItemKind::Enum(values) => {
                if values.is_empty() || meta.host {
                    return Err(name.span.error("expected a nonempty Meta enum"));
                }
                Kind::Enum
            }
            ItemKind::Nominal(decl) => match decl.kind {
                ast::Kind::Class => Kind::Class,
                ast::Kind::Data => Kind::Data,
                ast::Kind::Interface => Kind::Interface,
            },
            _ => unreachable!(),
        };
        if item.modifiers.is_async || item.modifiers.inline || (kind != Kind::Class && meta.open) {
            return Err(name.span.error("invalid modifier or inheritance on type"));
        }
        if kind == Kind::Interface && meta.host {
            return Err(name.span.error("native interfaces are not supported"));
        }
        if let Some(id) = meta.intrinsic {
            registry::register_type(&module, &mut registered, item, kind, id)?;
        }
        let def = DefId(item.name.symbol);
        let type_params: Vec<_> = item
            .generics
            .iter()
            .map(|p| module.tcx.param(def, 0, p.name.symbol))
            .collect();
        module.types.insert(
            name.text.clone(),
            Nominal {
                initializers: Vec::new(),
                ty: module.tcx.named(def, type_params.as_slice()),
                type_params,
                name,
                meta,
                kind,
                base: None,
                cases: vec![],
                interfaces: vec![],
                associated: BTreeMap::new(),
                generics: item
                    .generics
                    .iter()
                    .map(|p| module.symbols[p.name.symbol].to_owned())
                    .collect(),
                fields: Vec::new(),
                methods: Functions::default(),
                operators: BTreeMap::new(),
            },
        );
    }
    for item in items {
        let name = &module.symbols[item.name.symbol];
        if !matches!(item.kind, ItemKind::Function(_)) {
            generic_params(&item.generics, &module, Some(name))?;
            let owner = &module.types[name];
            if owner.kind == Kind::Interface {
                module.tcx.add_bound(
                    module.self_type(owner),
                    Bound {
                        interface: owner.ty,
                        span: item.name.span,
                        source: None,
                    },
                );
            }
        }
    }
    let requirements = Requirements::default();
    collect_member_types(&mut module, items, &requirements)?;
    for item in items {
        let name = &module.symbols[item.name.symbol];
        match &item.kind {
            ItemKind::Function(decl) => {
                let f = signature(
                    &module,
                    &requirements,
                    item,
                    decl,
                    None,
                    module.functions.overloads(name).len(),
                    target,
                )?;
                check_overload(&module, &module.functions, &f)?;
                module.functions.insert(f);
            }
            ItemKind::Nominal(decl) => {
                let owner = &module.types[name];
                let mut fields = Vec::new();
                let mut methods = Functions::default();
                let mut members = BTreeSet::new();
                for field in &decl.fields {
                    let meta = metadata(
                        &field.modifiers,
                        &field.name.spelling(&module.symbols),
                        target,
                        Some(owner),
                        Site::Field(field),
                    )?;
                    if field.modifiers.is_async
                        || field.modifiers.inline
                        || field.modifiers.overriding
                        || meta.open
                        || (owner.kind == Kind::Interface && meta.access != Access::Public)
                    {
                        return Err(field.name.span.error("invalid field modifier"));
                    }
                    if owner.kind == Kind::Data && field.mutable {
                        return Err(field
                            .name
                            .span
                            .error("a data class can only store let fields"));
                    }
                    if meta.is_static && (field.mutable || meta.intrinsic.is_none()) {
                        return Err(field
                            .name
                            .span
                            .error("expected a static intrinsic constant"));
                    }
                    if owner.kind != Kind::Interface
                        && owner.meta.intrinsic.is_some()
                        && meta.intrinsic.is_none()
                    {
                        return Err(field
                            .name
                            .span
                            .error("an intrinsic type cannot declare stored fields"));
                    }
                    if field.initial.is_some() && (owner.meta.host || owner.kind != Kind::Class) {
                        return Err(field
                            .name
                            .span
                            .error("only Meta classes may provide field initializers"));
                    }
                    if !members.insert(field.name.symbol) {
                        return Err(field.name.span.error("duplicate member"));
                    }
                    if meta.js_name.is_some() {
                        return Err(field
                            .name
                            .span
                            .error("@jsName requires a function, method or initializer"));
                    }
                    let ty = value_type(&module, Scope::nominal(owner, &requirements), &field.ty)?;
                    fields.push(Field {
                        name: field.name.spelling(&module.symbols),
                        meta,
                        mutable: field.mutable,
                        ty,
                    });
                }
                for (index, method) in decl.methods.iter().enumerate() {
                    let ItemKind::Function(decl) = &method.kind else {
                        unreachable!()
                    };
                    if members.contains(&method.name.symbol) {
                        return Err(method.name.span.error("duplicate member"));
                    }
                    let f = signature(
                        &module,
                        &requirements,
                        method,
                        decl,
                        Some(owner),
                        index,
                        target,
                    )?;
                    check_overload(&module, &methods, &f)?;
                    methods.insert(f);
                }
                let owner = module.types.get_mut(name).unwrap();
                owner.fields = fields;
                owner.methods = methods;
            }
            ItemKind::Enum(values) => {
                let owner = &module.types[name];
                let mut cases = Vec::new();
                let mut names = BTreeSet::new();
                for value in values {
                    check_name(&value.name, &module.symbols)?;
                    if !names.insert(value.name.symbol) {
                        return Err(value.name.span.error("duplicate enum case"));
                    }
                    let mut case = EnumCase {
                        name: value.name.spelling(&module.symbols),
                        fields: Vec::new(),
                    };
                    for (label, ty) in &value.fields {
                        if let Some(label) = label {
                            check_name(label, &module.symbols)?;
                        }
                        case.fields.push(Payload {
                            label: label.map(|l| module.symbols[l.symbol].to_owned()),
                            ty: value_type(&module, Scope::nominal(owner, &requirements), ty)?,
                        });
                    }
                    let mut keys = BTreeSet::new();
                    for i in 0..case.fields.len() {
                        let key = case.key(i);
                        if key == "tag" || !keys.insert(key) {
                            return Err(value
                                .name
                                .span
                                .error("duplicate or reserved associated value label"));
                        }
                    }
                    cases.push(case);
                }
                module.types.get_mut(name).unwrap().cases = cases;
            }
        }
    }
    requirements.solve(&mut module)?;
    registry::validate(&mut module)?;
    Ok(module)
}

/// Bounds and aliases can mention projections whose base is declared later.
/// Resolve everything available in each round and stop at the first fixed point.
fn resolve_dependencies<T: Copy>(
    mut pending: Vec<T>,
    mut resolve: impl FnMut(T) -> Result<()>,
) -> Result<()> {
    while !pending.is_empty() {
        let count = pending.len();
        let mut first_error = None;
        pending.retain(|item| match resolve(*item) {
            Ok(()) => false,
            Err(error) => {
                first_error.get_or_insert(error);
                true
            }
        });
        if pending.len() == count {
            return Err(first_error.unwrap());
        }
    }
    Ok(())
}

fn declare_bound(module: &Module, scope: Scope<'_>, param: Ty, syntax: &ast::Type) -> Result<()> {
    let interface = constraint(module, scope, syntax)?;
    let span = syntax.name.span;
    if !module
        .nominal(interface)
        .is_some_and(|o| o.kind == Kind::Interface)
    {
        return Err(span.error("a type parameter or associated type bound must be an interface"));
    }
    if module.tcx.contains(interface, param) {
        return Err(span.error("recursively expanding interface bound"));
    }
    if !module.tcx.add_bound(
        param,
        Bound {
            interface,
            span,
            source: None,
        },
    ) {
        return Err(span.error("duplicate interface bound"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Dependency<'a> {
    Bound(Ty, &'a ast::Type),
    Alias(&'a ast::Associated, &'a [ast::Associated]),
    Parents(&'a [ast::Type]),
}

/// A parent might use an alias, an alias might project a bounded type, and a
/// bound might mention inherited requirements. Publish associated names first,
/// then resolve all three kinds of dependencies together.
fn collect_member_types(
    module: &mut Module,
    items: &[ast::Declaration],
    requirements: &Requirements,
) -> Result<()> {
    let mut pending = Vec::new();
    for item in items {
        if matches!(item.kind, ItemKind::Function(_)) {
            continue;
        }
        let symbol = item.name.symbol;
        let owner = module.types.get_mut(&module.symbols[symbol]).unwrap();
        for (&param, syntax) in owner.type_params.iter().zip(&item.generics) {
            for bound in &syntax.bounds {
                pending.push((symbol, Dependency::Bound(param, bound)));
            }
        }
        let ItemKind::Nominal(decl) = &item.kind else {
            continue;
        };
        let mut names = BTreeSet::new();
        for syntax in &decl.associated {
            let name = syntax.name.spelling(&module.symbols);
            check_name(&syntax.name, &module.symbols)?;
            if builtin(&name.text)
                || owner.generics.contains(&name.text)
                || !names.insert(syntax.name.symbol)
            {
                return Err(name.span.error("duplicate or reserved associated type"));
            }
            if owner.kind == Kind::Interface {
                let ty = module.tcx.project(owner.ty, syntax.name.symbol);
                for bound in &syntax.bounds {
                    pending.push((symbol, Dependency::Bound(ty, bound)));
                }
                owner.associated.insert(
                    name.text.clone(),
                    Associated {
                        name,
                        ty,
                        bounds: Vec::new(),
                    },
                );
            } else {
                pending.push((symbol, Dependency::Alias(syntax, &decl.associated)));
            }
        }
        if !decl.bases.is_empty() {
            pending.push((symbol, Dependency::Parents(&decl.bases)));
        }
    }

    fn mentions(ty: &ast::Type, name: Symbol) -> bool {
        ty.name.symbol == name || ty.args.iter().any(|t| mentions(t, name))
    }

    resolve_dependencies(pending, |(symbol, dependency)| {
        let key = &module.symbols[symbol];
        let owner = &module.types[key];
        let scope = Scope::nominal(owner, requirements);
        match dependency {
            Dependency::Bound(param, syntax) => declare_bound(module, scope, param, syntax)?,
            Dependency::Alias(item, members) => {
                let name = item.name.spelling(&module.symbols);
                let syntax = item.ty.as_ref().unwrap();
                // An alias shadows globals even before we resolve it. On its
                // own right hand side the name still denotes the global.
                if members.iter().any(|other| {
                    other.name.symbol != item.name.symbol
                        && !owner
                            .associated
                            .contains_key(&module.symbols[other.name.symbol])
                        && mentions(syntax, other.name.symbol)
                }) {
                    return Err(name.span.error("cyclic associated type definition"));
                }
                let ty = value_type(module, scope, syntax)?;
                module
                    .tcx
                    .define_alias(DefId(symbol), &owner.type_params, item.name.symbol, ty);
                module.types.get_mut(key).unwrap().associated.insert(
                    name.text.clone(),
                    Associated {
                        name,
                        ty,
                        bounds: Vec::new(),
                    },
                );
            }
            Dependency::Parents(bases) => {
                let mut base = None;
                let mut interfaces = Vec::new();
                for syntax in bases {
                    let ty = constraint(module, scope, syntax)?;
                    let span = syntax.name.span;
                    let TyKind::Named(n, args) = module.kind(ty) else {
                        return Err(span.error("expected a class or interface"));
                    };
                    let parent = &module.types[n];
                    if parent.kind == Kind::Interface {
                        if interfaces.contains(&ty) {
                            return Err(span.error("duplicate interface"));
                        }
                        interfaces.push(ty);
                    } else if parent.meta.open
                        && owner.kind == Kind::Class
                        && !owner.meta.host
                        && args.is_empty()
                        && base.is_none()
                        && interfaces.is_empty()
                    {
                        base = Some(n.to_owned());
                    } else {
                        return Err(span
                            .error("expected an interface or one leading native open base class"));
                    }
                }
                let owner = module.types.get_mut(key).unwrap();
                owner.base = base;
                owner.interfaces = interfaces;
            }
        }
        Ok(())
    })?;
    crate::interfaces::validate_graph(module)
}

// Labels, effects and result types cannot distinguish two overloads.
// Rename generic parameters by position before comparing input types.
fn check_overload(module: &Module, functions: &Functions, f: &Function) -> Result<()> {
    for other in functions.overloads(&f.id.name) {
        if f.meta.getter || other.meta.getter {
            return Err(f
                .name
                .span
                .error("a computed property cannot be overloaded"));
        }
        if f.variadic || other.variadic {
            return Err(f.name.span.error("variadic functions cannot be overloaded"));
        }
        let subst = other
            .type_params
            .iter()
            .copied()
            .zip(f.type_params.iter().copied())
            .collect();
        if f.params.iter().map(|p| p.ty).eq(other
            .params
            .iter()
            .map(|p| module.tcx.substitute(p.ty, &subst)))
        {
            return Err(f.name.span.error(format!(
                "duplicate overload '{}' with the same parameter types",
                f.name.text
            )));
        }
    }
    Ok(())
}

fn signature(
    module: &Module,
    requirements: &Requirements,
    item: &ast::Item,
    decl: &ast::Function,
    owner: Option<&Nominal>,
    index: usize,
    target: &str,
) -> Result<Function> {
    let name = item.name.spelling(&module.symbols);
    let meta = metadata(&item.modifiers, &name, target, owner, Site::Function(decl))?;
    let span = item.name.span;
    let generics = generic_params(&item.generics, module, None)?;
    if !generics.is_empty() && (decl.initializer || meta.operator.is_some()) {
        return Err(
            span.error("initializers and operator requirements cannot introduce type parameters")
        );
    }
    if meta.is_static {
        return Err(span.error("static is supported on intrinsic constants only"));
    }
    if meta.getter
        && (item.modifiers.is_async || item.modifiers.overriding || meta.operator.is_some())
    {
        return Err(span.error("invalid modifier on computed property"));
    }
    if owner.is_some_and(|o| o.kind == Kind::Data && !o.meta.host && o.meta.intrinsic.is_none())
        && name.text == "copy"
    {
        return Err(span.error("copy is synthesized for data classes"));
    }
    if let Some(owner) = owner
        && generics
            .iter()
            .any(|g| owner.generics.contains(g) || owner.associated.contains_key(g))
    {
        return Err(span.error("method type parameter shadows a member type"));
    }
    if decl.variadic
        && ((!meta.host && meta.intrinsic.is_none()) || owner.is_some() || decl.params.len() != 1)
    {
        return Err(span.error("variadic arguments require a single-parameter bound function"));
    }
    if owner.is_some_and(|t| t.kind == Kind::Interface)
        && (item.modifiers.inline
            || item.modifiers.overriding
            || decl.initializer
            || meta.access != Access::Public)
    {
        return Err(span.error("an interface requires public instance member signatures"));
    }
    if meta.open && !owner.is_some_and(|t| t.meta.open) {
        return Err(span.error("an open method requires an open class"));
    }
    if item.modifiers.is_async && (decl.initializer || item.modifiers.inline) {
        return Err(span.error("initializers and inline functions cannot be async"));
    }
    if decl.initializer {
        if item.modifiers.inline || meta.open || item.modifiers.overriding {
            return Err(span.error("initializers cannot be inline, open or overriding"));
        }
        if let Some(t) = owner
            && decl.super_args.is_some() != t.base.is_some()
        {
            return Err(span.error("only a derived initializer must delegate to super"));
        }
    }
    let own_params: Vec<_> = item
        .generics
        .iter()
        .map(|p| match owner {
            Some(o) => module.tcx.method_param(
                DefId(module.symbols.lookup(&o.name.text).unwrap()),
                item.name.symbol,
                index,
                p.name.symbol,
            ),
            None => module
                .tcx
                .param(DefId(item.name.symbol), index, p.name.symbol),
        })
        .collect();
    let scope = Scope {
        requirements: Some(requirements),
        owner,
        params: &own_params,
    };
    let constraints = item
        .generics
        .iter()
        .zip(&own_params)
        .flat_map(|(parameter, &id)| parameter.bounds.iter().map(move |syntax| (id, syntax)))
        .collect();
    resolve_dependencies(constraints, |(id, syntax)| {
        declare_bound(module, scope, id, syntax)
    })?;
    let mut params = Vec::with_capacity(decl.params.len());
    let mut names = BTreeSet::new();
    for param in &decl.params {
        check_name(&param.name, &module.symbols)?;
        if !names.insert(param.name.symbol) {
            return Err(param.name.span.error("duplicate parameter"));
        }
        let ty = value_type(module, scope, &param.ty)?;
        params.push(Param {
            name: param.name.spelling(&module.symbols),
            ty,
        });
    }
    let result = decl
        .result
        .as_ref()
        .map(|ty| resolve(module, scope, ty))
        .transpose()?
        .unwrap_or(Ty::UNIT);
    if meta.getter && result == Ty::UNIT {
        return Err(span.error("a computed property must return a value"));
    }
    match meta.operator {
        Some(
            Operator::Equal
            | Operator::Less
            | Operator::Greater
            | Operator::LessEqual
            | Operator::GreaterEqual,
        ) if result != Ty::BOOL => {
            return Err(span.error("comparison operators must return Bool"));
        }
        Some(Operator::IndexSet) if result != Ty::UNIT => {
            return Err(span.error("operator '[]=' must return Unit"));
        }
        Some(op) if op != Operator::IndexSet && result == Ty::UNIT => {
            return Err(span.error(format!("operator '{}' must return a value", op.spelling())));
        }
        _ => {}
    }
    for (parameter, &id) in item.generics.iter().zip(&own_params) {
        let generic = &parameter.name.spelling(&module.symbols);
        if !params.iter().any(|p| module.tcx.contains(p.ty, id))
            && !module.tcx.contains(result, id)
            && !own_params
                .iter()
                .flat_map(|&p| module.bounds(p))
                .any(|b| module.tcx.contains(b, id))
        {
            return Err(generic.span.error("unused function type parameter"));
        }
    }
    let id = FunctionId {
        index: 0,
        owner: owner.map(|t| t.name.text.clone()),
        name: if decl.initializer {
            INIT.to_owned()
        } else {
            module.symbols[item.name.symbol].to_owned()
        },
    };
    Ok(Function {
        name,
        id: id.into(),
        pool: ExprPool::default(),
        meta,
        generics,
        type_params: own_params,
        inline: item.modifiers.inline,
        is_async: item.modifiers.is_async,
        overrides: item.modifiers.overriding,
        variadic: decl.variadic,
        params,
        result,
        body: Vec::new(),
    })
}

pub(crate) fn public_type(module: &Module, ty: &Ty, name: &Ident) -> Result<()> {
    if let TyKind::Named(n, _) = module.kind(*ty) {
        let data = &module.types[n];
        if !data.meta.host && !data.meta.exported {
            return Err(name.span.error(format!(
                "exported signature refers to non-exported type '{n}'"
            )));
        }
    }
    for arg in module.args(*ty).iter() {
        public_type(module, arg, name)?;
    }
    Ok(())
}

pub fn validate(module: &Module) -> Result<()> {
    crate::interfaces::validate(module)?;
    for ty in module.types.values() {
        if ty.meta.exported {
            for bound in ty.type_params.iter().flat_map(|&p| module.bounds(p)) {
                public_type(module, &bound, &ty.name)?;
            }
            for member in ty.associated.values() {
                public_type(module, &member.ty, &member.name)?;
                for bound in &member.bounds {
                    public_type(module, bound, &member.name)?;
                }
            }
        }
        let base = ty.base.as_ref().map(|b| &module.types[b]);
        if let Some(parent) = base
            && (!ty.methods.contains_key(INIT)
                || parent
                    .methods
                    .overloads(INIT)
                    .iter()
                    .all(|f| f.meta.access == Access::Private))
        {
            return Err(ty
                .name
                .span
                .error("inheritance requires an accessible base initializer and explicit init"));
        }
        for case in &ty.cases {
            for field in &case.fields {
                if ty.meta.exported {
                    public_type(module, &field.ty, &case.name)?;
                }
                check_layout(module, &field.ty, &mut vec![&ty.name.text], &case.name)?;
            }
        }
        for field in &ty.fields {
            let name = &field.name.text;
            if ty.kind == Kind::Data
                && !ty.meta.host
                && ty.meta.intrinsic.is_none()
                && !ty.methods.contains_key(INIT)
                && field.meta.access != Access::Public
            {
                return Err(field.name.span.error(
                    "a non-public stored field requires an explicit data class initializer",
                ));
            }
            if base.is_some_and(|t| t.field(name).is_some() || t.methods.contains_key(name)) {
                return Err(field
                    .name
                    .span
                    .error("fields cannot shadow inherited members"));
            }
            if field.meta.exported {
                public_type(module, &field.ty, &field.name)?;
            }
            if ty.kind == Kind::Data && !field.meta.is_static {
                check_layout(module, &field.ty, &mut vec![&ty.name.text], &field.name)?;
            }
        }
        for f in ty.methods.values().filter(|f| !f.is_init()) {
            if base.is_some_and(|t| t.field(&f.id.name).is_some()) {
                return Err(f.name.span.error("method conflicts with inherited field"));
            }
            let inherited = base.and_then(|t| module.implementation(t, f, &Substitution::new()));
            match inherited {
                None if f.overrides && base.is_some_and(|t| t.methods.contains_key(&f.id.name)) => {
                    return Err(f
                        .name
                        .span
                        .error("override does not match the inherited signature or access"));
                }
                None if f.overrides => {
                    return Err(f.name.span.error("no inherited method to override"));
                }
                Some(parent) if !parent.meta.open || !f.overrides => {
                    return Err(f
                        .name
                        .span
                        .error("overriding requires an open method and explicit override"));
                }
                Some(parent)
                    if parent.is_async != f.is_async
                        || parent.result != f.result
                        || parent
                            .params
                            .iter()
                            .map(|p| &p.ty)
                            .ne(f.params.iter().map(|p| &p.ty))
                        || f.meta.access == Access::Private
                        || (parent.meta.access == Access::Public
                            && f.meta.access != Access::Public) =>
                {
                    return Err(f
                        .name
                        .span
                        .error("override does not match the inherited signature or access"));
                }
                _ => {}
            }
        }
    }
    for f in module.functions().filter(|f| f.meta.exported) {
        public_type(module, &f.result, &f.name)?;
        for bound in f.type_params.iter().flat_map(|&p| module.bounds(p)) {
            public_type(module, &bound, &f.name)?;
        }
        for p in &f.params {
            public_type(module, &p.ty, &p.name)?;
        }
    }
    Ok(())
}

fn check_layout<'a>(
    module: &'a Module,
    ty: &Ty,
    stack: &mut Vec<&'a str>,
    name: &Ident,
) -> Result<()> {
    match module.kind(*ty) {
        TyKind::Optional(t) => check_layout(module, &t, stack, name)?,
        TyKind::Named(n, args) if matches!(module.types[n].kind, Kind::Data | Kind::Enum) => {
            if stack.contains(&n) {
                return Err(name.span.error("recursive data class or enum layout"));
            }
            let data = &module.types[n];
            // A native container may store elements indirectly. Its exposed
            // fields still participate in the ordinary layout check.
            if !data.meta.host && data.meta.intrinsic.is_none() {
                for arg in args.iter() {
                    check_layout(module, arg, stack, name)?;
                }
            }
            stack.push(n);
            for field in &data.fields {
                check_layout(module, &field.ty, stack, name)?;
            }
            for field in data.cases.iter().flat_map(|case| &case.fields) {
                check_layout(module, &field.ty, stack, name)?;
            }
            stack.pop();
        }
        _ => {}
    }
    Ok(())
}

use std::collections::{BTreeMap, BTreeSet};

use crate::types::*;
use meta_ir::*;
use meta_syntax::{
    Result,
    ast::{self, ItemKind},
};

fn metadata(
    item: &ast::Modifiers,
    name: &Ident,
    target: &str,
    parent: Option<&Metadata>,
    method_arity: Option<usize>,
) -> Result<Metadata> {
    check_spelling(&name.text, name.span)?;
    let external = item.external || parent.is_some_and(|m| m.external);
    let exported =
        item.export || (parent.is_some_and(|m| m.exported) && item.access != Access::Private);
    if parent.is_some() && (item.external || item.export) {
        return Err(name
            .span
            .error("members inherit external and export from their declaring type"));
    }
    if parent.is_none() && (item.access != Access::Public || item.overriding) {
        return Err(name
            .span
            .error("member modifier on a top-level declaration"));
    }
    if item.open && (!external || item.access == Access::Private) {
        return Err(name
            .span
            .error("only non-private external classes and methods can be open"));
    }
    if item.inline && (external || item.overriding) {
        return Err(name
            .span
            .error("an inline function cannot be external or override a method"));
    }
    if item.external && item.export {
        return Err(name
            .span
            .error("external declarations already belong to the host"));
    }
    let mut native = None;
    let mut operator = None;
    let mut js_name = None;
    for attr in &item.attributes {
        if attr.name.text == "jsName" {
            if !exported
                || external
                || item.overriding
                || !attr.options.is_empty()
                || js_name.is_some()
            {
                return Err(attr
                    .name
                    .span
                    .error("expected one @jsName on an exported function, method or initializer"));
            }
            js_name = Some(attr.value.text.clone());
            continue;
        }
        if attr.name.text == "operator" {
            let Some(arity) = method_arity else {
                return Err(attr
                    .name
                    .span
                    .error("@operator requires an instance method"));
            };
            if operator.is_some() {
                return Err(attr.name.span.error("duplicate @operator binding"));
            }
            if item.is_async {
                return Err(attr.name.span.error("operator methods must be synchronous"));
            }
            if !attr.options.is_empty() {
                return Err(attr
                    .name
                    .span
                    .error("@operator accepts only an operator spelling"));
            }
            operator = Some(Operator::lookup(&attr.value.text, arity).ok_or_else(|| {
                attr.value.span.error(format!(
                    "unsupported operator '{}' with {arity} explicit parameter(s)",
                    attr.value.text
                ))
            })?);
            continue;
        }
        if attr.name.text != "native" || !external {
            return Err(attr
                .name
                .span
                .error("expected @native on an external declaration or @operator on a method"));
        }
        if native.is_some() {
            return Err(attr.name.span.error("duplicate @native binding"));
        }
        let mut keys = BTreeSet::new();
        for (key, _) in &attr.options {
            if !keys.insert(&key.text) {
                return Err(key.span.error("duplicate @native option"));
            }
        }
        native = Some(attr.clone());
    }
    if item.external && native.is_none() {
        return Err(name.span.error(format!(
            "missing @native binding for '{}' on target '{target}'",
            name.text
        )));
    }
    Ok(Metadata {
        exported,
        external,
        access: item.access,
        open: item.open,
        native,
        operator,
        js_name,
    })
}

pub fn collect(items: &[ast::Declaration], symbols: Interner, target: &str) -> Result<Module> {
    let mut module = Module {
        symbols,
        ..Default::default()
    };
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
        let meta = metadata(&item.modifiers, &name, target, None, None)?;
        if meta.js_name.is_some() {
            return Err(name
                .span
                .error("@jsName requires a function, method or initializer"));
        }
        let kind = match &item.kind {
            ItemKind::Enum(values) => {
                if values.is_empty() || meta.external {
                    return Err(name.span.error("expected a nonempty Meta enum"));
                }
                Kind::Enum
            }
            ItemKind::Nominal(decl) => match decl.kind {
                ast::Kind::Class => Kind::Class,
                ast::Kind::Struct => Kind::Struct,
                ast::Kind::Interface => Kind::Interface,
            },
            _ => unreachable!(),
        };
        if item.modifiers.is_async || item.modifiers.inline || (kind != Kind::Class && meta.open) {
            return Err(name.span.error("invalid modifier or inheritance on type"));
        }
        if kind == Kind::Interface && meta.external {
            return Err(name.span.error("external interfaces are not supported"));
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
            generic_params(
                &item.generics,
                &module,
                matches!(item.kind, ItemKind::Enum(_)).then_some(name),
            )?;
            if let Some(bound) = item.generics.iter().find_map(|p| p.bound.as_ref()) {
                return Err(bound
                    .name
                    .span
                    .error("interface bounds are supported on functions only"));
            }
        }
        match &item.kind {
            ItemKind::Function(decl) => {
                let f = signature(&module, item, decl, None, target)?;
                check_overload(&module, &module.functions, &f)?;
                module.functions.insert(f);
            }
            ItemKind::Nominal(decl) => {
                let owner = &module.types[name];
                let mut base = None;
                let mut interfaces = Vec::new();
                for syntax in &decl.bases {
                    let ty = value_type(&module, &owner.type_params, syntax)?;
                    let span = syntax.name.span;
                    let TyKind::Named(n, args) = module.kind(ty) else {
                        return Err(span.error("expected a class or interface"));
                    };
                    let parent = &module.types[n];
                    if parent.kind == Kind::Interface
                        && matches!(owner.kind, Kind::Class | Kind::Interface)
                        && !owner.meta.external
                    {
                        if interfaces.contains(&ty) {
                            return Err(span.error("duplicate interface"));
                        }
                        interfaces.push(ty);
                    } else if parent.meta.open
                        && owner.kind == Kind::Class
                        && !owner.meta.external
                        && args.is_empty()
                        && base.is_none()
                        && interfaces.is_empty()
                    {
                        base = Some(n.to_owned());
                    } else {
                        return Err(span.error(
                            "expected an interface or one leading external open base class",
                        ));
                    }
                }
                let owner = module.types.get_mut(name).unwrap();
                owner.base = base;
                owner.interfaces = interfaces;
                let owner = &module.types[name];
                let mut fields = Vec::new();
                let mut methods = Functions::default();
                let mut members = BTreeSet::new();
                for field in &decl.fields {
                    let meta = metadata(
                        &field.modifiers,
                        &field.name.spelling(&module.symbols),
                        target,
                        Some(&owner.meta),
                        None,
                    )?;
                    if field.modifiers.is_async
                        || field.modifiers.inline
                        || field.modifiers.overriding
                        || meta.open
                        || (owner.kind == Kind::Interface && meta.access != Access::Public)
                    {
                        return Err(field.name.span.error("invalid field modifier"));
                    }
                    if owner.kind == Kind::Struct
                        && (field.mutable || meta.access != Access::Public)
                    {
                        return Err(field
                            .name
                            .span
                            .error("struct fields must be visible let bindings"));
                    }
                    if field.initial.is_some() && (owner.meta.external || owner.kind != Kind::Class)
                    {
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
                    let ty = value_type(&module, &owner.type_params, &field.ty)?;
                    fields.push(Field {
                        name: field.name.spelling(&module.symbols),
                        meta,
                        mutable: field.mutable,
                        ty,
                    });
                }
                for method in &decl.methods {
                    let ItemKind::Function(decl) = &method.kind else {
                        unreachable!()
                    };
                    if members.contains(&method.name.symbol) {
                        return Err(method.name.span.error("duplicate member"));
                    }
                    let f = signature(&module, method, decl, Some(owner), target)?;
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
                            ty: value_type(&module, &owner.type_params, ty)?,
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
    Ok(module)
}

// Labels, effects and result types cannot distinguish two overloads.
// Rename generic parameters by position before comparing input types.
fn check_overload(module: &Module, functions: &Functions, f: &Function) -> Result<()> {
    for other in functions.overloads(&f.id.name) {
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
    item: &ast::Item,
    decl: &ast::Function,
    owner: Option<&Nominal>,
    target: &str,
) -> Result<Function> {
    let name = item.name.spelling(&module.symbols);
    let meta = metadata(
        &item.modifiers,
        &name,
        target,
        owner.map(|t| &t.meta),
        (owner.is_some() && !decl.initializer).then_some(decl.params.len()),
    )?;
    let span = item.name.span;
    let generics = generic_params(&item.generics, module, None)?;
    if !generics.is_empty() && owner.is_some() {
        return Err(span.error("only top-level Meta functions support generic parameters"));
    }
    if decl.variadic && (!item.modifiers.external || owner.is_some() || decl.params.len() != 1) {
        return Err(span.error("variadic arguments require a single-parameter external function"));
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
        if let Some(t) = owner {
            if t.kind == Kind::Struct && !meta.external {
                return Err(span.error("Meta structs have a memberwise initializer"));
            }
            if decl.super_args.is_some() != t.base.is_some() {
                return Err(span.error("only a derived initializer must delegate to super"));
            }
        }
    }
    let own_params: Vec<_> = item
        .generics
        .iter()
        .map(|p| {
            module.tcx.param(
                DefId(item.name.symbol),
                module.functions.overloads(&name.text).len(),
                p.name.symbol,
            )
        })
        .collect();
    let type_params = owner.map_or(own_params.as_slice(), |t| &t.type_params);
    let mut params = Vec::with_capacity(decl.params.len());
    let mut names = BTreeSet::new();
    for param in &decl.params {
        check_name(&param.name, &module.symbols)?;
        if !names.insert(param.name.symbol) {
            return Err(param.name.span.error("duplicate parameter"));
        }
        let ty = value_type(module, type_params, &param.ty)?;
        params.push(Param {
            name: param.name.spelling(&module.symbols),
            ty,
        });
    }
    let result = decl
        .result
        .as_ref()
        .map(|ty| resolve(module, type_params, ty))
        .transpose()?
        .unwrap_or(Ty::UNIT);
    match meta.operator {
        Some(Operator::IndexSet) if result != Ty::UNIT => {
            return Err(span.error("operator '[]=' must return Unit"));
        }
        Some(op) if op != Operator::IndexSet && result == Ty::UNIT => {
            return Err(span.error(format!("operator '{}' must return a value", op.spelling())));
        }
        _ => {}
    }
    let mut bounds = BTreeMap::new();
    for (parameter, &id) in item.generics.iter().zip(&own_params) {
        let generic = &parameter.name.spelling(&module.symbols);
        if let Some(syntax) = &parameter.bound {
            let bound = value_type(module, type_params, syntax)?;
            if !matches!(module.kind(bound), TyKind::Named(n, _) if module.types[n].kind == Kind::Interface)
            {
                return Err(syntax
                    .name
                    .span
                    .error("a type parameter bound must be an interface"));
            }
            if module.tcx.contains(bound, id) {
                return Err(syntax
                    .name
                    .span
                    .error("recursive type parameter bounds are unsupported"));
            }
            bounds.insert(generic.text.clone(), bound);
        }
        if !params.iter().any(|p| module.tcx.contains(p.ty, id)) && !module.tcx.contains(result, id)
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
        bounds,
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
        if !data.meta.external && !data.meta.exported {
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
            if base.is_some_and(|t| t.field(name).is_some() || t.methods.contains_key(name)) {
                return Err(field
                    .name
                    .span
                    .error("fields cannot shadow inherited members"));
            }
            if field.meta.exported {
                public_type(module, &field.ty, &field.name)?;
            }
            if ty.kind == Kind::Struct {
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
        for bound in f.bounds.values() {
            public_type(module, bound, &f.name)?;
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
        TyKind::Named(n, args) if matches!(module.types[n].kind, Kind::Struct | Kind::Enum) => {
            if stack.contains(&n) {
                return Err(name.span.error("recursive struct or enum layout"));
            }
            for arg in args.iter() {
                check_layout(module, arg, stack, name)?;
            }
            let data = &module.types[n];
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

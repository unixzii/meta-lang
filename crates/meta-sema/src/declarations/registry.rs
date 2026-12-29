//! Contracts for the compiler-defined part of the embedded library.
//! A declaration must be validated before any of its operations can be used.
use std::collections::BTreeSet;

use meta_ir::*;
use meta_syntax::{Result, ast};

/// Reject a mismatched storage declaration before assigning compact IDs.
/// Operation signatures are checked separately after member resolution.
pub(super) fn register_type(
    module: &Module,
    registered: &mut BTreeSet<Intrinsic>,
    item: &ast::Item,
    kind: Kind,
    intrinsic: Intrinsic,
) -> Result<()> {
    use Intrinsic::*;
    let span = item
        .modifiers
        .attributes
        .iter()
        .find(|a| a.name.text == "intrinsic")
        .unwrap()
        .name
        .span;
    let (expected, arity) = match intrinsic {
        List | Set => (Kind::Data, 1),
        Map => (Kind::Data, 2),
        MutableList | MutableSet => (Kind::Class, 1),
        MutableMap => (Kind::Class, 2),
        StringIndex | UnicodeScalar => (Kind::Data, 0),
        MapLike => (Kind::Interface, 2),
        Traversable | Iterator | Iterable | Collection | ListLike | SetLike => (Kind::Interface, 1),
        MapKey | Equatable | Comparable | Numeric | SignedNumeric | Integer | SignedInteger
        | UnsignedInteger | FloatingPoint => (Kind::Interface, 0),
        id if id.primitive().is_some() => (Kind::Data, 0),
        _ => return Err(span.error("expected a type or interface intrinsic")),
    };
    if kind != expected || item.generics.len() != arity {
        return Err(span.error(format!(
            "intrinsic '{}' expects a {expected:?} declaration with {arity} type parameter(s)",
            intrinsic.key()
        )));
    }
    if !registered.insert(intrinsic) {
        return Err(span.error(format!("duplicate type intrinsic '{}'", intrinsic.key())));
    }
    if let Some(ty) = intrinsic.primitive() {
        module.tcx.register_scalar(DefId(item.name.symbol), ty);
    }
    Ok(())
}

/// Only the declaration carrying the representation ID can supply a native
/// operation. A matching spelling or a user-level conformance is insufficient.
pub(super) fn validate(module: &mut Module) -> Result<()> {
    let mut operations = BTreeSet::new();
    for data in module.types.values() {
        if matches!(
            data.meta.intrinsic,
            Some(Intrinsic::Map | Intrinsic::MutableMap | Intrinsic::Set | Intrinsic::MutableSet)
        ) && !keyed(module, data.type_params[0])
        {
            return Err(data
                .meta
                .intrinsic_span
                .unwrap()
                .error("native keyed collection requires a MapKey bound"));
        }
        let mut families = BTreeSet::new();
        for attr in &data.meta.literals {
            let family = attr.value.text.as_str();
            let eligible = match family {
                "integer" => data.ty.numeric(),
                "decimal" => data.ty.floating(),
                "boolean" => data.ty == Ty::BOOL,
                "string" => data.ty == Ty::TEXT,
                _ => false,
            };
            if !eligible {
                return Err(attr.value.span.error(format!(
                    "unsupported literal binding '{family}' for '{}'",
                    data.name.text
                )));
            }
            if !families.insert(family) {
                return Err(attr.name.span.error("duplicate literal binding"));
            }
            let inferred = match attr.options.as_slice() {
                [] => false,
                [(key, value)]
                    if key.text == "inferred" && matches!(value.text.as_str(), "yes" | "no") =>
                {
                    value.text == "yes"
                }
                _ => {
                    return Err(attr
                        .name
                        .span
                        .error("expected @literal option 'inferred: yes' or 'inferred: no'"));
                }
            };
            if inferred
                && module
                    .literal_defaults
                    .insert(family.to_owned(), data.ty)
                    .is_some()
            {
                return Err(attr.name.span.error("duplicate inferred literal binding"));
            }
        }
        if data.kind == Kind::Interface
            && let Some(role) = data.meta.intrinsic
        {
            validate_protocol(module, data, role)?;
        }
        for field in &data.fields {
            if let Some(op) = field.meta.intrinsic {
                let ok = !field.mutable
                    && !field.meta.has_body
                    && property(module, data, op, field.ty, field.meta.is_static);
                validate_operation(&mut operations, &field.meta, Some(data.ty), op, ok)?;
            }
        }
    }
    for f in module.functions() {
        let Some(op) = f.meta.intrinsic else { continue };
        let owner = f.id.owner.as_ref().map(|name| &module.types[name]);
        let ok = !f.is_init()
            && !f.is_async
            && !f.overrides
            && !f.meta.is_static
            && match owner {
                Some(data) if f.meta.getter => {
                    f.has_fallback()
                        && f.params.is_empty()
                        && property(module, data, op, f.result, false)
                }
                Some(data) => {
                    !f.variadic && f.type_params.is_empty() && method(module, data, op, f)
                }
                None => factory(module, op, f),
            };
        validate_operation(&mut operations, &f.meta, owner.map(|d| d.ty), op, ok)?;
    }
    for family in ["integer", "decimal", "string", "boolean"] {
        if !module.literal_defaults.contains_key(family) {
            let span = module
                .types
                .values()
                .next()
                .map(|d| d.name.span)
                .unwrap_or_default();
            return Err(span.error(format!("missing inferred '{family}' literal binding")));
        }
    }
    Ok(())
}

fn validate_operation(
    operations: &mut BTreeSet<(Option<Ty>, Intrinsic)>,
    meta: &Metadata,
    receiver: Option<Ty>,
    op: Intrinsic,
    valid: bool,
) -> Result<()> {
    let span = meta.intrinsic_span.expect("intrinsic annotation");
    if !valid {
        return Err(span.error(format!(
            "invalid receiver, signature or effects for intrinsic '{}'",
            op.key()
        )));
    }
    if !operations.insert((receiver, op)) {
        return Err(span.error(format!("duplicate intrinsic operation '{}'", op.key())));
    }
    Ok(())
}

fn instance(m: &Module, ty: Ty, id: Intrinsic, args: &[Ty]) -> bool {
    m.intrinsic(ty) == Some(id) && &*m.args(ty) == args
}

fn keyed(m: &Module, key: Ty) -> bool {
    m.interfaces(&key)
        .iter()
        .any(|&ty| m.intrinsic(ty) == Some(Intrinsic::MapKey))
}

fn entry(m: &Module, ty: Ty, args: &[Ty]) -> bool {
    let Some(data) = m.nominal(ty) else {
        return false;
    };
    data.meta.trusted
        && data.kind == Kind::Data
        && data.name.text == "MapEntry"
        && &*m.args(ty) == args
        && matches!(&data.fields[..], [key, value] if
            key.name.text == "key" && value.name.text == "value" &&
            data.type_params == [key.ty, value.ty])
}

fn factory(m: &Module, op: Intrinsic, f: &Function) -> bool {
    use Intrinsic::*;
    let result = match op {
        ListNew => List,
        MutableListNew => MutableList,
        MapNew => Map,
        MutableMapNew => MutableMap,
        SetNew => Set,
        MutableSetNew => MutableSet,
        _ => return false,
    };
    instance(m, f.result, result, &f.type_params)
        && match f.type_params.as_slice() {
            [t] => {
                f.variadic
                    && matches!(&f.params[..], [p] if p.ty == *t)
                    && (matches!(result, List | MutableList) || keyed(m, *t))
            }
            [k, _] => !f.variadic && f.params.is_empty() && keyed(m, *k),
            _ => false,
        }
}

fn property(m: &Module, owner: &Nominal, op: Intrinsic, ty: Ty, is_static: bool) -> bool {
    use Intrinsic::*;
    if is_static {
        return matches!(op, MinValue | MaxValue) && owner.ty.numeric() && ty == owner.ty;
    }
    match (owner.meta.intrinsic, op) {
        (Some(List | MutableList), ListSize)
        | (Some(Map | MutableMap), MapSize)
        | (Some(Set | MutableSet), SetSize)
        | (Some(Text), ScalarCount | Utf8Count)
        | (Some(UnicodeScalar), ScalarValue) => ty == Ty::I32,
        (Some(List | MutableList), ListIsEmpty)
        | (Some(Map | MutableMap), MapIsEmpty)
        | (Some(Set | MutableSet), SetIsEmpty)
        | (Some(Text), TextIsEmpty)
        | (Some(F32 | F64), IsNaN | IsFinite) => ty == Ty::BOOL,
        (Some(Text), StartIndex | EndIndex) => m.intrinsic(ty) == Some(StringIndex),
        (Some(UnicodeScalar), ScalarString) => ty == Ty::TEXT,
        (Some(Map | MutableMap), MapEntries) => {
            m.intrinsic(ty) == Some(List) && entry(m, m.args(ty)[0], &owner.type_params)
        }
        _ => false,
    }
}

fn signature(f: &Function, params: &[Ty], result: Ty) -> bool {
    f.result == result && f.params.iter().map(|p| p.ty).eq(params.iter().copied())
}

fn method(m: &Module, owner: &Nominal, op: Intrinsic, f: &Function) -> bool {
    use Intrinsic::*;
    let Some(repr) = owner.meta.intrinsic else {
        return false;
    };
    // A write effect requires reference storage. Each write is then checked
    // against the corresponding family and its precise element or key type.
    if op.writes() && owner.kind != Kind::Class {
        return false;
    }
    let args = owner.type_params.as_slice();
    let ty = owner.ty;
    let sig = |params: &[Ty], result| signature(f, params, result);
    let conversion = |id| f.params.is_empty() && instance(m, f.result, id, args);
    let index = |i: usize| {
        f.params
            .get(i)
            .is_some_and(|p| m.intrinsic(p.ty) == Some(StringIndex))
    };
    match op {
        Equals | LessThan | LessEqual | GreaterThan | GreaterEqual => {
            (ty.numeric()
                || matches!(repr, Text | UnicodeScalar | StringIndex)
                || (repr == Bool && op == Equals))
                && sig(&[ty], Ty::BOOL)
        }
        Add | Subtract | Multiply | Divide => ty.numeric() && sig(&[ty], ty),
        Remainder => ty.integer() && sig(&[ty], ty),
        Negate | Abs => matches!(repr, I8 | I16 | I32 | I64 | F32 | F64) && sig(&[], ty),
        Rounded | Floor | Ceil => ty.floating() && sig(&[], ty),
        TextAdd => repr == Text && sig(&[ty], ty),
        StartsWith | EndsWith | Contains => repr == Text && sig(&[ty], Ty::BOOL),
        SliceScalars => repr == Text && sig(&[Ty::I32, Ty::I32], ty),
        IndexAfter | IndexBefore => {
            repr == Text
                && f.params.len() == 1
                && index(0)
                && m.intrinsic(f.result) == Some(StringIndex)
        }
        ScalarAt => {
            repr == Text
                && f.params.len() == 1
                && index(0)
                && m.intrinsic(f.result) == Some(UnicodeScalar)
        }
        Slice => repr == Text && f.params.len() == 2 && index(0) && index(1) && f.result == ty,
        ListGet => matches!(repr, List | MutableList) && sig(&[Ty::I32], args[0]),
        ListGetOrNull => {
            matches!(repr, List | MutableList) && sig(&[Ty::I32], m.tcx.optional(args[0]))
        }
        ListAppend => repr == MutableList && sig(&[args[0]], Ty::UNIT),
        ListSet | ListInsert => repr == MutableList && sig(&[Ty::I32, args[0]], Ty::UNIT),
        ListRemoveAt => repr == MutableList && sig(&[Ty::I32], args[0]),
        ListClear => repr == MutableList && sig(&[], Ty::UNIT),
        ToList => repr == MutableList && conversion(List),
        ToMutableList => repr == List && conversion(MutableList),
        MapGet => matches!(repr, Map | MutableMap) && sig(&[args[0]], m.tcx.optional(args[1])),
        MapContainsKey => matches!(repr, Map | MutableMap) && sig(&[args[0]], Ty::BOOL),
        MapSet => repr == MutableMap && sig(args, Ty::UNIT),
        MapRemove => repr == MutableMap && sig(&[args[0]], Ty::UNIT),
        MapClear => repr == MutableMap && sig(&[], Ty::UNIT),
        ToMap => repr == MutableMap && conversion(Map),
        ToMutableMap => repr == Map && conversion(MutableMap),
        SetContains => matches!(repr, Set | MutableSet) && sig(args, Ty::BOOL),
        SetAdd | SetRemove => repr == MutableSet && sig(args, Ty::UNIT),
        SetClear => repr == MutableSet && sig(&[], Ty::UNIT),
        ToSet => repr == MutableSet && conversion(Set),
        ToMutableSet => repr == Set && conversion(MutableSet),
        _ => false,
    }
}

/// Check the protocol operations a backend can invoke without a source call.
/// Other requirements are ordinary Meta declarations and use witness matching.
fn validate_protocol(m: &Module, data: &Nominal, role: Intrinsic) -> Result<()> {
    use Intrinsic::*;
    let args = &data.type_params;
    let requires = |name, params: &[Ty], result, operator| {
        data.methods.get(name).is_some_and(|f| {
            f.type_params.is_empty()
                && !f.is_async
                && f.meta.operator == operator
                && signature(f, params, result)
        })
    };
    let parent = |role| data.interfaces.iter().any(|&t| instance(m, t, role, args));
    let field = |name, ty| data.field(name).is_some_and(|f| !f.mutable && f.ty == ty);
    let receiver = m.self_type(data);
    let valid = match role {
        Equatable => requires("equals", &[receiver], Ty::BOOL, Some(Operator::Equal)),
        Comparable => {
            parent(Equatable) && requires("lessThan", &[receiver], Ty::BOOL, Some(Operator::Less))
        }
        MapKey | Traversable => {
            data.associated.is_empty()
                && data.fields.is_empty()
                && data.methods.values().next().is_none()
                && data.interfaces.is_empty()
        }
        Iterator => {
            requires("hasNext", &[], Ty::BOOL, None) && requires("next", &[], args[0], None)
        }
        Iterable => {
            parent(Traversable)
                && data.associated.get("Cursor").is_some_and(|cursor| {
                    cursor
                        .bounds
                        .iter()
                        .any(|&t| instance(m, t, Iterator, args))
                        && requires("iterator", &[], cursor.ty, None)
                })
        }
        Collection => parent(Traversable) && field("size", Ty::I32) && field("isEmpty", Ty::BOOL),
        ListLike => {
            parent(Collection) && requires("get", &[Ty::I32], args[0], Some(Operator::IndexGet))
        }
        MapLike => {
            keyed(m, args[0])
                && data
                    .interfaces
                    .iter()
                    .any(|&t| m.intrinsic(t) == Some(Collection) && entry(m, m.args(t)[0], args))
                && requires("containsKey", &[args[0]], Ty::BOOL, None)
                && requires(
                    "get",
                    &[args[0]],
                    m.tcx.optional(args[1]),
                    Some(Operator::IndexGet),
                )
        }
        SetLike => {
            keyed(m, args[0]) && parent(Collection) && requires("contains", args, Ty::BOOL, None)
        }
        _ => true,
    };
    if !valid {
        return Err(data.meta.intrinsic_span.unwrap().error(format!(
            "invalid intrinsic interface contract for '{}'",
            role.key()
        )));
    }
    Ok(())
}

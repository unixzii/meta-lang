//! Only checked declaration IDs select native operations. Never dispatch a
//! user-defined method just because it has the same public spelling.
use super::*;

pub(super) fn wide(ty: Ty) -> bool {
    matches!(ty, Ty::I64 | Ty::U64)
}

pub(super) fn limits(ty: Ty) -> (&'static str, &'static str) {
    match ty {
        Ty::I8 => ("-128", "127"),
        Ty::I16 => ("-32768", "32767"),
        Ty::I32 => ("-2147483648", "2147483647"),
        Ty::I64 => ("-9223372036854775808n", "9223372036854775807n"),
        Ty::U8 => ("0", "255"),
        Ty::U16 => ("0", "65535"),
        Ty::U32 => ("0", "4294967295"),
        Ty::U64 => ("0n", "18446744073709551615n"),
        Ty::F32 => ("-3.4028234663852886e+38", "3.4028234663852886e+38"),
        Ty::F64 => ("-Number.MAX_VALUE", "Number.MAX_VALUE"),
        _ => unreachable!("numeric type"),
    }
}

pub(super) fn int_literal(ty: Ty, n: i128) -> String {
    if wide(ty) {
        format!("{n}n")
    } else {
        n.to_string()
    }
}

pub(super) fn normalize(ty: Ty, value: String) -> String {
    match ty {
        Ty::I8 => format!("((({value}) << 24) >> 24)"),
        Ty::I16 => format!("((({value}) << 16) >> 16)"),
        Ty::I32 => format!("(({value}) | 0)"),
        Ty::U8 => format!("(({value}) & 255)"),
        Ty::U16 => format!("(({value}) & 65535)"),
        Ty::U32 => format!("(({value}) >>> 0)"),
        Ty::I64 => format!("BigInt.asIntN(64, {value})"),
        Ty::U64 => format!("BigInt.asUintN(64, {value})"),
        Ty::F32 => format!("Math.fround({value})"),
        _ => format!("({value})"),
    }
}

pub(super) fn convert(src: Ty, dest: Ty, mode: Conversion, value: &str) -> String {
    if dest.floating() {
        let cast = |argument: &str| match (wide(src), dest) {
            (true, Ty::F32) => format!("__metaWideFloat32({argument})"),
            (true, _) => format!("Number({argument})"),
            (_, Ty::F32) => format!("Math.fround({argument})"),
            _ => format!("({argument})"),
        };
        if matches!(mode, Conversion::Exact) {
            return format!("(x => __metaExactFloat(x, {}))({value})", cast("x"));
        }
        return cast(value);
    }
    let (low, high) = limits(dest);
    let mode = match mode {
        Conversion::Exact => "exact",
        Conversion::Clamping => "clamp",
        Conversion::Truncating => "truncate",
        Conversion::Cast => {
            // Narrow in BigInt before crossing into Number.
            let value = match (wide(src), wide(dest)) {
                (true, false) => format!("Number(BigInt.asUintN(32, {value}))"),
                (false, true) if src.floating() => format!("BigInt(Math.trunc({value}))"),
                (false, true) => format!("BigInt({value})"),
                _ => value.to_owned(),
            };
            return normalize(dest, value);
        }
    };
    format!("__metaConvertInteger({value}, {low}, {high}, \"{mode}\")")
}

impl Generator<'_> {
    pub(super) fn operation(&self, op: Intrinsic, ty: Ty, r: &str, args: &[String]) -> String {
        use Intrinsic::*;
        let nominal = self.module.intrinsic(ty);
        let types = self.module.args(ty);
        let mutable = matches!(nominal, Some(MutableList | MutableMap));
        // Mutable storage can be shared with host code. Protect a retained
        // snapshot when an element enters or leaves that storage.
        let item = types.last().copied();
        let protect = item.is_some_and(|t| self.snapshot(t));
        let a = if protect
            && matches!(
                op,
                MutableListNew | ListAppend | ListSet | ListInsert | MapSet
            ) {
            args.iter()
                .enumerate()
                .map(|(i, value)| {
                    if i == 0 && matches!(op, ListSet | ListInsert | MapSet) {
                        value.clone()
                    } else {
                        self.boundary(item.unwrap(), value, false)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            args.join(", ")
        };
        let read = |value: String, nullable: bool| {
            if !mutable {
                return value;
            }
            let ty = item.unwrap();
            if !protect && !matches!(self.module.tcx.required(ty), Ty::F32) {
                return value;
            }
            self.boundary(
                if nullable {
                    self.module.tcx.optional(ty)
                } else {
                    ty
                },
                &value,
                true,
            )
        };
        match op {
            ListNew | MutableListNew => format!("[{a}]"),
            MapNew | MutableMapNew => "new globalThis.Map()".into(),
            SetNew | MutableSetNew => format!("new globalThis.Set([{a}])"),
            ListSize | EndIndex => format!("__metaInt32({r}.length)"),
            ListIsEmpty | TextIsEmpty => format!("({r}.length === 0)"),
            ListGet => read(format!("__metaGet({r}, {a})"), false),
            ListGetOrNull => read(format!("__metaGetOrNull({r}, {a})"), true),
            ListSet => format!("__metaSet({r}, {a})"),
            ListAppend => format!("void {r}.push({a})"),
            ListInsert => format!("__metaInsert({r}, {a})"),
            ListRemoveAt => read(format!("__metaRemoveAt({r}, {a})"), false),
            ListClear => format!("void ({r}.length = 0)"),
            ToList | ToMutableList if protect || item == Some(Ty::F32) => {
                let value = self.boundary(item.unwrap(), "v", mutable);
                format!("Array.from({r}, v => {value})")
            }
            ToList | ToMutableList => format!("{r}.slice()"),
            MapSize | SetSize => format!("__metaInt32({r}.size)"),
            MapIsEmpty | SetIsEmpty => format!("({r}.size === 0)"),
            MapGet => read(format!("({r}.get({a}) ?? null)"), true),
            MapContainsKey | SetContains => format!("{r}.has({a})"),
            MapEntries => format!(
                "Array.from({r}, ([k, v]) => new MapEntry(k, {}))",
                read("v".into(), false)
            ),
            MapSet => format!("void {r}.set({a})"),
            MapRemove | SetRemove => format!("void {r}.delete({a})"),
            MapClear | SetClear => format!("{r}.clear()"),
            ToMap | ToMutableMap if protect || item == Some(Ty::F32) => {
                let value = self.boundary(item.unwrap(), "v[1]", mutable);
                format!("__metaValues({r}, globalThis.Map, false, v => [v[0], {value}])")
            }
            ToMap | ToMutableMap => format!("new globalThis.Map({r})"),
            SetAdd => format!("void {r}.add({a})"),
            ToSet | ToMutableSet => format!("new globalThis.Set({r})"),
            Equals => self.binary(Binary::Eq, ty, r, &a),
            LessThan => self.binary(Binary::Lt, ty, r, &a),
            GreaterThan => self.binary(Binary::Gt, ty, r, &a),
            GreaterEqual => self.binary(Binary::Ge, ty, r, &a),
            LessEqual => self.binary(Binary::Le, ty, r, &a),
            Add | TextAdd => self.binary(Binary::Add, ty, r, &a),
            Subtract => self.binary(Binary::Sub, ty, r, &a),
            Multiply => self.binary(Binary::Mul, ty, r, &a),
            Divide => self.binary(Binary::Div, ty, r, &a),
            Remainder => self.binary(Binary::Rem, ty, r, &a),
            Negate => normalize(ty, format!("-({r})")),
            Abs if wide(ty) => normalize(ty, format!("(x => x < 0n ? -x : x)({r})")),
            Abs => normalize(ty, format!("Math.abs({r})")),
            MinValue => format!("({})", limits(ty).0),
            MaxValue => format!("({})", limits(ty).1),
            IsNaN => format!("Number.isNaN({r})"),
            IsFinite => format!("Number.isFinite({r})"),
            Rounded => format!("__metaRound({r})"),
            Floor => format!("Math.floor({r})"),
            Ceil => format!("Math.ceil({r})"),
            ScalarCount => format!("__metaScalarCount({r})"),
            Utf8Count => format!("__metaUtf8Count({r})"),
            StartsWith => format!("{r}.startsWith({a})"),
            EndsWith => format!("{r}.endsWith({a})"),
            Contains => format!("{r}.includes({a})"),
            SliceScalars => format!("__metaSlice({r}, {a})"),
            StartIndex => format!("({r}, 0)"),
            IndexAfter => format!("__metaAdvance({r}, {a})"),
            IndexBefore => format!("__metaRetreat({r}, {a})"),
            ScalarAt => format!("__metaScalar({r}, {a})"),
            Slice => format!("__metaSubstring({r}, {a})"),
            ScalarValue => r.to_owned(),
            ScalarString => format!("String.fromCodePoint({r})"),
            _ => unreachable!("expected a checked operation, got {op:?}"),
        }
    }

    pub(super) fn call(
        &self,
        f: &Function,
        ty: Ty,
        receiver: Option<&str>,
        args: &[String],
    ) -> String {
        let r = receiver.unwrap_or_default();
        if let Some(op) = f.meta.intrinsic {
            return self.operation(op, ty, r, args);
        }
        let a = args.join(", ");
        let Some(owner) = f.id.owner.as_ref().map(|n| &self.module.types[n]) else {
            return format!("{}({a})", overloads::function(self.module, f));
        };
        if (owner.meta.intrinsic.is_some() || owner.meta.host)
            && !f.meta.host
            && !f.meta.requirement
        {
            let helper = helper_name(f);
            let suffix = if args.is_empty() { "" } else { ", " };
            return format!("{helper}.call({r}{suffix}{a})");
        }
        if f.meta.getter {
            return format!("{r}.{}", self.method(f));
        }
        match (owner.meta.intrinsic, f.id.name.as_str()) {
            (Some(Intrinsic::Equatable), "equals") => format!("__metaEquals({r}, {a})"),
            (Some(Intrinsic::Comparable), "lessThan") => format!("__metaLessThan({r}, {a})"),
            (Some(Intrinsic::ListLike), "get") => format!("__metaReadList({r}, {a})"),
            (Some(Intrinsic::MapLike), "get") => format!("({r}.get({a}) ?? null)"),
            (Some(Intrinsic::MapLike), "containsKey") => format!("__metaReadMap({r}, {a})"),
            (Some(Intrinsic::SetLike), "contains") => format!("__metaReadSet({r}, {a})"),
            _ => format!("{r}.{}({a})", self.method(f)),
        }
    }
}

pub(super) fn helper_name(f: &Function) -> String {
    format!(
        "__metaMethod${}${}${}",
        f.id.owner.as_ref().unwrap(),
        f.id.name,
        f.id.index
    )
}

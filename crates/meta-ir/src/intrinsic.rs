//! The embedded library is the only source of representation and operation IDs.
use crate::{Module, Ty};

macro_rules! intrinsics {
    ($($id:ident => $key:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Intrinsic { $($id,)* }
        impl Intrinsic {
            pub fn parse(key: &str) -> Option<Self> {
                Some(match key { $($key => Self::$id,)* _ => return None })
            }
            pub fn key(self) -> &'static str {
                match self { $(Self::$id => $key,)* }
            }
        }
    };
}

intrinsics! {
    Bool => "bool", Text => "string", StringIndex => "stringIndex", UnicodeScalar => "unicodeScalar",
    I8 => "i8", I16 => "i16", I32 => "i32", I64 => "i64",
    U8 => "u8", U16 => "u16", U32 => "u32", U64 => "u64", F32 => "f32", F64 => "f64",
    MapKey => "mapKey", Iterator => "iterator", Iterable => "traversable.iterator", Traversable => "traversable",
    Collection => "collection", ListLike => "listLike", MapLike => "mapLike", SetLike => "setLike",
    Equatable => "equatable", Comparable => "comparable", Numeric => "numeric", SignedNumeric => "signedNumeric",
    Integer => "integer", SignedInteger => "signedInteger", UnsignedInteger => "unsignedInteger", FloatingPoint => "floatingPoint",
    List => "list", MutableList => "mutableList", Map => "map", MutableMap => "mutableMap", Set => "set", MutableSet => "mutableSet",
    ListNew => "list.new", MutableListNew => "mutableList.new", MapNew => "map.new", MutableMapNew => "mutableMap.new",
    SetNew => "set.new", MutableSetNew => "mutableSet.new",
    ListSize => "list.size", ListIsEmpty => "list.isEmpty", ListGet => "list.get", ListGetOrNull => "list.getOrNull",
    ListSet => "list.set", ListAppend => "list.append", ListInsert => "list.insert", ListRemoveAt => "list.removeAt", ListClear => "list.clear",
    ToList => "list.snapshot", ToMutableList => "list.mutable",
    MapSize => "map.size", MapIsEmpty => "map.isEmpty", MapGet => "map.get", MapSet => "map.set", MapContainsKey => "map.containsKey",
    MapEntries => "map.entries", MapRemove => "map.remove", MapClear => "map.clear", ToMap => "map.snapshot", ToMutableMap => "map.mutable",
    SetSize => "set.size", SetIsEmpty => "set.isEmpty", SetContains => "set.contains", SetAdd => "set.add", SetRemove => "set.remove",
    SetClear => "set.clear", ToSet => "set.snapshot", ToMutableSet => "set.mutable",
    Equals => "scalar.equals", LessThan => "scalar.lessThan",
    GreaterThan => "scalar.greaterThan", GreaterEqual => "scalar.greaterEqual", LessEqual => "scalar.lessEqual", Add => "number.add", Subtract => "number.subtract", Multiply => "number.multiply",
    Divide => "number.divide", Remainder => "integer.remainder", Negate => "number.negate", Abs => "number.abs",
    MinValue => "number.minValue", MaxValue => "number.maxValue", IsNaN => "float.isNaN", IsFinite => "float.isFinite",
    Rounded => "float.rounded", Floor => "float.floor", Ceil => "float.ceil",
    TextAdd => "string.add", TextIsEmpty => "string.isEmpty", ScalarCount => "string.scalarCount", Utf8Count => "string.utf8Count",
    StartsWith => "string.startsWith", EndsWith => "string.endsWith", Contains => "string.contains", SliceScalars => "string.sliceScalars",
    StartIndex => "string.startIndex", EndIndex => "string.endIndex", IndexAfter => "string.indexAfter", IndexBefore => "string.indexBefore",
    ScalarAt => "string.scalarAt", Slice => "string.slice", ScalarValue => "unicodeScalar.value", ScalarString => "unicodeScalar.string",
}

impl Intrinsic {
    pub fn primitive(self) -> Option<Ty> {
        use Intrinsic::*;
        Some(match self {
            Bool => Ty::BOOL,
            Text => Ty::TEXT,
            I8 => Ty::I8,
            I16 => Ty::I16,
            I32 => Ty::I32,
            I64 => Ty::I64,
            U8 => Ty::U8,
            U16 => Ty::U16,
            U32 => Ty::U32,
            U64 => Ty::U64,
            F32 => Ty::F32,
            F64 => Ty::F64,
            _ => return None,
        })
    }

    pub fn writes(self) -> bool {
        use Intrinsic::*;
        matches!(
            self,
            ListSet
                | ListAppend
                | ListInsert
                | ListRemoveAt
                | ListClear
                | MapSet
                | MapRemove
                | MapClear
                | SetAdd
                | SetRemove
                | SetClear
        )
    }
}

impl Module {
    pub fn intrinsic(&self, ty: Ty) -> Option<Intrinsic> {
        self.nominal(ty)?.meta.intrinsic
    }
}

impl Ty {
    pub fn fits(self, value: i128) -> bool {
        match self {
            Self::I8 => i8::try_from(value).is_ok(),
            Self::U8 => u8::try_from(value).is_ok(),
            Self::I16 => i16::try_from(value).is_ok(),
            Self::U16 => u16::try_from(value).is_ok(),
            Self::I32 => i32::try_from(value).is_ok(),
            Self::U32 => u32::try_from(value).is_ok(),
            Self::I64 => i64::try_from(value).is_ok(),
            Self::U64 => u64::try_from(value).is_ok(),
            _ => false,
        }
    }
}

impl Intrinsic {
    /// Preconditions that may trap in a validly typed program. Floating-point
    /// division follows IEEE rules, unlike a division with an integer receiver.
    pub fn may_fail(self, receiver: Ty) -> bool {
        use Intrinsic::*;
        match self {
            Divide => receiver.integer(),
            Remainder | ListGet | ListSet | ListInsert | ListRemoveAt | ListSize | MapSize
            | SetSize | ScalarCount | Utf8Count | IndexAfter | IndexBefore | ScalarAt | Slice
            | SliceScalars | EndIndex => true,
            _ => false,
        }
    }
}

impl crate::Function {
    /// An optional intrinsic keeps its ordinary type-checked Meta body.
    pub fn has_fallback(&self) -> bool {
        self.meta.intrinsic.is_some() && self.meta.has_body
    }
}

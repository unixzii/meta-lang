//! Canonical types belong to a compilation. Substitutions use the identity of
//! the formal parameter, so equally spelled parameters cannot capture each other.
use crate::{Kind, Module, Nominal, Symbol};
use meta_syntax::Span;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub type Substitution = BTreeMap<TyId, TyId>;
pub type Ty = TyId;

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TyId(u32);

impl TyId {
    pub const UNIT: Self = Self(0);
    pub const BOOL: Self = Self(1);
    pub const I32: Self = Self(2);
    pub const F64: Self = Self(3);
    pub const TEXT: Self = Self(4);
    pub const U8: Self = Self(5);
    pub const F32: Self = Self(6);
    pub const U32: Self = Self(7);
    pub const I8: Self = Self(8);
    pub const I16: Self = Self(9);
    pub const U16: Self = Self(10);
    pub const I64: Self = Self(11);
    pub const U64: Self = Self(12);
    const FIRST_COMPOUND: u32 = 13;

    pub fn integer(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::U8
                | Self::I16
                | Self::U16
                | Self::I32
                | Self::U32
                | Self::I64
                | Self::U64
        )
    }

    pub fn floating(self) -> bool {
        matches!(self, Self::F64 | Self::F32)
    }

    pub fn numeric(self) -> bool {
        self.integer() || self.floating()
    }
}

/// A nominal type or a top-level function group in the module namespace.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct DefId(pub Symbol);

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct TypeParamId {
    pub owner: DefId,
    pub method: Option<Symbol>,
    pub overload: usize,
    pub name: Symbol,
}

/// Keep the common zero-, one- and two-argument shapes allocation-free.
/// Longer lists share immutable storage with the canonical key.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct TypeArgs(Args);

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Args {
    Empty,
    One([Ty; 1]),
    Two([Ty; 2]),
    Many(Rc<[Ty]>),
}

impl TypeArgs {
    fn new(args: &[Ty]) -> Self {
        Self(match args {
            [] => Args::Empty,
            [a] => Args::One([*a]),
            [a, b] => Args::Two([*a, *b]),
            _ => Args::Many(args.into()),
        })
    }
}

impl std::ops::Deref for TypeArgs {
    type Target = [Ty];
    fn deref(&self) -> &[Ty] {
        match &self.0 {
            Args::Empty => &[],
            Args::One(a) => a,
            Args::Two(a) => a,
            Args::Many(a) => a,
        }
    }
}

/// A signature stores its result last so generic traversal sees every type.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Signature {
    types: TypeArgs,
    pub is_async: bool,
}

impl Signature {
    pub fn params(&self) -> &[Ty] {
        &self.types[..self.types.len() - 1]
    }

    pub fn result(&self) -> Ty {
        *self.types.last().unwrap()
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Key {
    Named(DefId, TypeArgs),
    Param(TypeParamId),
    Projection(Ty, Symbol),
    Optional(Ty),
    Function(Signature),
}

/// Short-lived inspection view. No borrow of the interning table escapes,
/// so a visitor may intern a new type during recursive traversal.
#[derive(Debug)]
pub enum TyKind<'a> {
    Unit,
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F32,
    F64,
    Text,
    Named(&'a str, TypeArgs),
    Param(&'a str),
    Projection(Ty, &'a str),
    Optional(Ty),
    Function(Signature),
}

/// An instantiated interface bound and the signature edge that introduced it.
/// The source pair identifies the original formal and its pre-substitution bound.
#[derive(Debug, Clone, Copy)]
pub struct Bound {
    pub interface: Ty,
    pub span: Span,
    pub source: Option<(Ty, Ty)>,
}

#[derive(Debug, Default)]
struct Table {
    ids: HashMap<Key, Ty>,
    keys: Vec<Key>,
    bounds: BTreeMap<Ty, Vec<Bound>>,
    scalars: HashMap<Ty, DefId>,
    aliases: HashMap<(DefId, Symbol), (TypeArgs, Ty)>,
}

#[derive(Debug, Default)]
pub struct TypeContext(RefCell<Table>);

impl TypeContext {
    fn intern(&self, key: Key) -> Ty {
        let mut table = self.0.borrow_mut();
        if let Some(&id) = table.ids.get(&key) {
            return id;
        }
        let index = table.keys.len() + Ty::FIRST_COMPOUND as usize;
        let ty = TyId(index.try_into().expect("type table exhausted"));
        table.keys.push(key.clone());
        table.ids.insert(key, ty);
        ty
    }

    fn key(&self, ty: Ty) -> Key {
        self.0.borrow().keys[(ty.0 - Ty::FIRST_COMPOUND) as usize].clone()
    }

    pub fn named(&self, def: DefId, args: impl AsRef<[Ty]>) -> Ty {
        self.intern(Key::Named(def, TypeArgs::new(args.as_ref())))
    }

    pub fn param(&self, owner: DefId, overload: usize, name: Symbol) -> Ty {
        self.intern(Key::Param(TypeParamId {
            owner,
            method: None,
            overload,
            name,
        }))
    }

    pub fn method_param(&self, owner: DefId, method: Symbol, overload: usize, name: Symbol) -> Ty {
        self.intern(Key::Param(TypeParamId {
            owner,
            method: Some(method),
            overload,
            name,
        }))
    }

    pub fn register_scalar(&self, def: DefId, ty: Ty) {
        let mut table = self.0.borrow_mut();
        table.scalars.insert(ty, def);
        table.ids.insert(Key::Named(def, TypeArgs::new(&[])), ty);
    }

    /// An inferred bound on a type or associated declaration must not
    /// capture a parameter local to one of its generic methods.
    pub fn bound_in_scope(&self, param: Ty, bound: Ty) -> bool {
        let (owner, method) = match self.key(param) {
            Key::Param(p) => (p.owner, p.method.map(|name| (name, p.overload))),
            Key::Projection(base, _) => {
                let Key::Named(owner, _) = self.key(base) else {
                    return false;
                };
                (owner, None)
            }
            _ => return false,
        };
        fn valid(tcx: &TypeContext, ty: Ty, owner: DefId, method: Option<(Symbol, usize)>) -> bool {
            if ty.0 < Ty::FIRST_COMPOUND {
                return true;
            }
            let nested = |&t: &Ty| valid(tcx, t, owner, method);
            match tcx.key(ty) {
                Key::Param(p) => {
                    p.owner == owner
                        && p.method
                            .is_none_or(|name| Some((name, p.overload)) == method)
                }
                Key::Projection(t, _) | Key::Optional(t) => nested(&t),
                Key::Named(_, args) | Key::Function(Signature { types: args, .. }) => {
                    args.iter().all(nested)
                }
            }
        }
        valid(self, bound, owner, method)
    }

    pub fn add_bound(&self, param: Ty, bound: Bound) -> bool {
        let mut table = self.0.borrow_mut();
        let bounds = table.bounds.entry(param).or_default();
        if bounds.iter().any(|b| b.interface == bound.interface) {
            return false;
        }
        bounds.push(bound);
        true
    }

    pub fn requirements(&self, param: Ty) -> Vec<Bound> {
        self.0
            .borrow()
            .bounds
            .get(&param)
            .cloned()
            .unwrap_or_default()
    }

    pub fn constrained_types(&self) -> Vec<Ty> {
        self.0.borrow().bounds.keys().copied().collect()
    }

    pub fn define_alias(&self, owner: DefId, params: &[Ty], name: Symbol, ty: Ty) {
        self.0
            .borrow_mut()
            .aliases
            .insert((owner, name), (TypeArgs::new(params), ty));
    }

    /// Keep projections symbolic in a generic body. Substituting a concrete
    /// receiver (including during inline expansion) resolves its witness.
    pub fn project(&self, base: Ty, name: Symbol) -> Ty {
        if base.0 >= Ty::FIRST_COMPOUND
            && let Key::Named(def, args) = self.key(base)
        {
            let alias = self.0.borrow().aliases.get(&(def, name)).cloned();
            if let Some((params, ty)) = alias {
                let subst = params.iter().copied().zip(args.iter().copied()).collect();
                return self.substitute(ty, &subst);
            }
        }
        self.intern(Key::Projection(base, name))
    }

    pub fn function(&self, params: &[Ty], result: Ty, is_async: bool) -> Ty {
        let args = match params {
            [] => TypeArgs::new(&[result]),
            [a] => TypeArgs::new(&[*a, result]),
            _ => TypeArgs::new(&[params, &[result]].concat()),
        };
        self.intern(Key::Function(Signature {
            types: args,
            is_async,
        }))
    }

    pub fn optional(&self, ty: Ty) -> Ty {
        if self.required(ty) != ty {
            ty
        } else {
            self.intern(Key::Optional(ty))
        }
    }

    pub fn required(&self, ty: Ty) -> Ty {
        if ty.0 >= Ty::FIRST_COMPOUND
            && let Key::Optional(inner) = self.key(ty)
        {
            inner
        } else {
            ty
        }
    }

    pub fn contains(&self, ty: Ty, param: Ty) -> bool {
        if ty.0 < Ty::FIRST_COMPOUND {
            return false;
        }
        match self.key(ty) {
            Key::Param(_) => ty == param,
            Key::Projection(base, _) => ty == param || self.contains(base, param),
            Key::Optional(inner) => self.contains(inner, param),
            Key::Named(_, args) | Key::Function(Signature { types: args, .. }) => {
                args.iter().any(|a| self.contains(*a, param))
            }
        }
    }

    pub fn substitute(&self, ty: Ty, subst: &Substitution) -> Ty {
        if subst.is_empty() || ty.0 < Ty::FIRST_COMPOUND {
            return ty;
        }
        let sub = |arg| self.substitute(arg, subst);
        match self.key(ty) {
            Key::Param(_) => subst.get(&ty).copied().unwrap_or(ty),
            Key::Projection(base, name) => {
                // The self type of an interface only substitutes in projection
                // position. The same interface in a bound stays a constraint.
                let receiver = subst.get(&base).copied().unwrap_or_else(|| sub(base));
                self.project(receiver, name)
            }
            Key::Named(def, args) => match &*args {
                [] => ty,
                [a] => self.named(def, [sub(*a)]),
                [a, b] => self.named(def, [sub(*a), sub(*b)]),
                _ => self.named(def, args.iter().copied().map(sub).collect::<Vec<_>>()),
            },
            Key::Function(sig) => {
                let params = sig.params().iter().copied().map(sub).collect::<Vec<_>>();
                self.function(&params, sub(sig.result()), sig.is_async)
            }
            Key::Optional(inner) => self.optional(sub(inner)),
        }
    }
}

impl Module {
    pub fn requirement_path(&self, mut ty: Ty, mut interface: Ty) -> String {
        let mut path = Vec::new();
        loop {
            path.push(match self.tcx.key(ty) {
                Key::Param(id) => {
                    let owner = &self.symbols[id.owner.0];
                    let method = id
                        .method
                        .map(|n| format!(".{}", &self.symbols[n]))
                        .unwrap_or_default();
                    format!("{owner}{method}.{}", &self.symbols[id.name])
                }
                _ => self.describe(ty),
            });
            let Some(source) = self
                .tcx
                .requirements(ty)
                .iter()
                .find(|b| b.interface == interface)
                .and_then(|b| b.source)
            else {
                break;
            };
            (ty, interface) = source;
        }
        path.join(" -> ")
    }

    pub fn kind(&self, ty: Ty) -> TyKind<'_> {
        match ty {
            Ty::UNIT => TyKind::Unit,
            Ty::BOOL => TyKind::Bool,
            Ty::I8 => TyKind::I8,
            Ty::I16 => TyKind::I16,
            Ty::I32 => TyKind::I32,
            Ty::I64 => TyKind::I64,
            Ty::U16 => TyKind::U16,
            Ty::U32 => TyKind::U32,
            Ty::U64 => TyKind::U64,
            Ty::U8 => TyKind::U8,
            Ty::F32 => TyKind::F32,
            Ty::F64 => TyKind::F64,
            Ty::TEXT => TyKind::Text,
            _ => match self.tcx.key(ty) {
                Key::Named(def, args) => TyKind::Named(&self.symbols[def.0], args),
                Key::Param(p) => TyKind::Param(&self.symbols[p.name]),
                Key::Projection(base, name) => TyKind::Projection(base, &self.symbols[name]),
                Key::Function(sig) => TyKind::Function(sig),
                Key::Optional(t) => TyKind::Optional(t),
            },
        }
    }

    pub fn name(&self, ty: Ty) -> &str {
        if ty.0 < Ty::FIRST_COMPOUND
            && let Some(id) = self.tcx.0.borrow().scalars.get(&ty)
        {
            return &self.symbols[id.0];
        }
        match self.kind(ty) {
            TyKind::Unit => "Unit",
            TyKind::Bool => "Bool",
            TyKind::I8 => "Int8",
            TyKind::I16 => "Int16",
            TyKind::I32 => "Int32",
            TyKind::I64 => "Int64",
            TyKind::U16 => "UInt16",
            TyKind::U32 => "UInt32",
            TyKind::U64 => "UInt64",
            TyKind::U8 => "UInt8",
            TyKind::F32 => "Float32",
            TyKind::F64 => "Float64",
            TyKind::Text => "String",
            TyKind::Named(n, _) | TyKind::Param(n) | TyKind::Projection(_, n) => n,
            TyKind::Optional(_) => "Optional",
            TyKind::Function(_) => "<function>",
        }
    }

    pub fn args(&self, ty: Ty) -> TypeArgs {
        match self.kind(ty) {
            TyKind::Named(_, args) | TyKind::Function(Signature { types: args, .. }) => args,
            TyKind::Optional(inner) => TypeArgs::new(&[inner]),
            _ => TypeArgs::new(&[]),
        }
    }

    /// Scalar IDs and parameterized nominal IDs share one declaration table.
    pub fn nominal(&self, ty: Ty) -> Option<&Nominal> {
        match self.kind(ty) {
            TyKind::Unit
            | TyKind::Optional(_)
            | TyKind::Function(_)
            | TyKind::Param(_)
            | TyKind::Projection(_, _) => None,
            _ => self.types.get(self.name(ty)),
        }
    }

    /// Direct requirements. A use of T.Item sees the bounds owned by the
    /// declaring interface with its primary arguments and Self substituted.
    pub fn bounds(&self, ty: Ty) -> Vec<Ty> {
        match self.kind(ty) {
            TyKind::Param(_) => self
                .tcx
                .requirements(ty)
                .iter()
                .map(|b| b.interface)
                .collect(),
            TyKind::Projection(base, name) => {
                let Some((view, member)) = self.associated(base, name) else {
                    return Vec::new();
                };
                // A declaration's own associated type still refers to
                // symbolic Self. Substitute only through an actual receiver.
                let subst = if member.ty == ty {
                    Substitution::new()
                } else {
                    self.member_subst(view, base)
                };
                self.tcx
                    .requirements(member.ty)
                    .iter()
                    .map(|b| self.tcx.substitute(b.interface, &subst))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// Return every distinct interface specialization, including the bounds
    /// of a generic receiver. Deduplicate diamonds before visiting children.
    pub fn interfaces(&self, ty: &Ty) -> Vec<Ty> {
        let mut result = self.bounds(*ty);
        let mut pending = result.clone();
        if self.nominal(*ty).is_some() {
            pending.push(*ty);
        }
        while let Some(view) = pending.pop() {
            let data = &self.types[self.name(view)];
            if data.interfaces.is_empty() {
                continue;
            }
            let subst = self.member_subst(view, *ty);
            for &parent in &data.interfaces {
                let interface = self.tcx.substitute(parent, &subst);
                if !result.contains(&interface) {
                    // Keep conflicts for diagnosis, but never expand another
                    // specialization of the same declaration during lookup.
                    if !result.iter().any(|&t| self.name(t) == self.name(interface)) {
                        pending.push(interface);
                    }
                    result.push(interface);
                }
            }
        }
        result
    }

    pub fn associated(&self, base: Ty, name: &str) -> Option<(Ty, &crate::Associated)> {
        if let Some(owner) = self.nominal(base) {
            if let Some(item) = owner.associated.get(name) {
                return Some((base, item));
            }
            if owner.kind != Kind::Interface {
                return None;
            }
        }
        for view in self.interfaces(&base) {
            if let Some(item) = self.types[self.name(view)].associated.get(name) {
                return Some((view, item));
            }
        }
        None
    }

    /// Self has its own parameter identity, separate from an occurrence
    /// of the declaring interface in a bound.
    pub fn self_type(&self, owner: &Nominal) -> Ty {
        if owner.kind != Kind::Interface {
            return owner.ty;
        }
        self.tcx.param(
            DefId(self.symbols.lookup(&owner.name.text).unwrap()),
            0,
            self.symbols.lookup("Self").unwrap(),
        )
    }

    /// Substitute both the primary parameters of a declaring interface and
    /// its associated types relative to the original (possibly generic) receiver.
    pub fn member_subst(&self, view: Ty, receiver: Ty) -> Substitution {
        let data = &self.types[self.name(view)];
        let mut subst: Substitution = data
            .type_params
            .iter()
            .copied()
            .zip(self.args(view).iter().copied())
            .collect();
        if data.kind == crate::Kind::Interface {
            // This also rebases inherited associated types referenced by a
            // requirement declared on the refining interface.
            subst.insert(data.ty, receiver);
            subst.insert(self.self_type(data), receiver);
        }
        subst
    }

    pub fn describe(&self, ty: Ty) -> String {
        match self.kind(ty) {
            TyKind::Projection(base, name) => return format!("{}.{name}", self.describe(base)),
            TyKind::Function(sig) => {
                let params = sig
                    .params()
                    .iter()
                    .map(|&t| self.describe(t))
                    .collect::<Vec<_>>();
                let prefix = if sig.is_async { "async " } else { "" };
                return format!(
                    "{prefix}({}) -> {}",
                    params.join(", "),
                    self.describe(sig.result())
                );
            }
            TyKind::Optional(t) if matches!(self.kind(t), TyKind::Function(_)) => {
                return format!("({})?", self.describe(t));
            }
            TyKind::Optional(t) => return format!("{}?", self.describe(t)),
            _ => {}
        }
        let args = self.args(ty);
        let name = self.name(ty);
        if args.is_empty() {
            return name.to_owned();
        }
        let args = args
            .iter()
            .map(|&a| self.describe(a))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{name}<{args}>")
    }
}

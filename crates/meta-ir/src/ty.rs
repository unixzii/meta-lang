//! Canonical types belong to a compilation. Substitutions use the identity of
//! the formal parameter, so equally spelled parameters cannot capture each other.
use crate::{Module, Symbol};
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
    const FIRST_COMPOUND: u32 = 7;

    pub fn integer(self) -> bool {
        matches!(self, Self::I32 | Self::U8)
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
    I32,
    U8,
    F32,
    F64,
    Text,
    Named(&'a str, TypeArgs),
    Param(&'a str),
    Projection(Ty, &'a str),
    Optional(Ty),
    Function(Signature),
}

/// Representation requirements are independent of interface conformance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    MapKey,
}

#[derive(Debug, Default)]
struct Table {
    ids: HashMap<Key, Ty>,
    keys: Vec<Key>,
    bounds: HashMap<Ty, Ty>,
    // Inferred requirements remember their source parameter for diagnostics.
    requirements: HashMap<(Ty, Capability), Option<Ty>>,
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

    pub fn require(&self, param: Ty, capability: Capability, source: Option<Ty>) -> bool {
        let mut table = self.0.borrow_mut();
        if let std::collections::hash_map::Entry::Vacant(slot) =
            table.requirements.entry((param, capability))
        {
            slot.insert(source);
            true
        } else {
            false
        }
    }

    pub fn requires(&self, param: Ty, capability: Capability) -> bool {
        self.0
            .borrow()
            .requirements
            .contains_key(&(param, capability))
    }

    pub fn set_bound(&self, param: Ty, bound: Ty) {
        self.0.borrow_mut().bounds.insert(param, bound);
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
    pub fn supports(&self, ty: Ty, capability: Capability) -> bool {
        match self.kind(ty) {
            TyKind::Param(_) => self.tcx.requires(ty, capability),
            TyKind::Projection(base, name) => self
                .associated(base, name)
                .is_some_and(|(_, item)| self.tcx.requires(item.ty, capability)),
            _ => match capability {
                Capability::MapKey => ty.numeric() || matches!(ty, Ty::BOOL | Ty::TEXT),
            },
        }
    }

    pub fn requirement_path(&self, mut ty: Ty, capability: Capability) -> String {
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
            let Some(source) = self.tcx.0.borrow().requirements[&(ty, capability)] else {
                break;
            };
            ty = source;
        }
        path.join(" -> ")
    }

    pub fn kind(&self, ty: Ty) -> TyKind<'_> {
        match ty {
            Ty::UNIT => TyKind::Unit,
            Ty::BOOL => TyKind::Bool,
            Ty::I32 => TyKind::I32,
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
        match self.kind(ty) {
            TyKind::Unit => "Unit",
            TyKind::Bool => "Bool",
            TyKind::I32 => "Int32",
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

    /// A constraint is a lookup view only. The expression retains its own type.
    pub fn bound(&self, ty: Ty) -> Ty {
        match self.kind(ty) {
            TyKind::Param(_) => self.tcx.0.borrow().bounds.get(&ty).copied().unwrap_or(ty),
            TyKind::Projection(base, member) => {
                if let Some((source, item)) = self.associated(base, member)
                    && let Some(bound) = item.bound
                {
                    return self.tcx.substitute(bound, &self.member_subst(source, base));
                }
                ty
            }
            _ => ty,
        }
    }

    pub fn associated(&self, base: Ty, name: &str) -> Option<(Ty, &crate::Associated)> {
        let view = self.bound(base);
        let TyKind::Named(n, _) = self.kind(view) else {
            return None;
        };
        let owner = &self.types[n];
        if let Some(item) = owner.associated.get(name) {
            return Some((view, item));
        }
        if owner.kind == crate::Kind::Interface {
            for parent in self.interfaces(&base) {
                if let Some(item) = self.types[self.name(parent)].associated.get(name) {
                    return Some((parent, item));
                }
            }
        }
        None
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

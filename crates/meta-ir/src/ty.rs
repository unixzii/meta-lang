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
    const FIRST_COMPOUND: u32 = 5;

    pub fn numeric(self) -> bool {
        matches!(self, Self::I32 | Self::F64)
    }
}

/// Top-level names are unique within today's single module namespace.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct DefId(pub Symbol);

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct TypeParamId {
    pub owner: DefId,
    pub name: Symbol,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum Key {
    Named(DefId, Rc<[Ty]>),
    Param(TypeParamId),
    Optional(Ty),
    Result(Ty, Ty),
}

/// Short-lived inspection view. No borrow of the interning table escapes,
/// so a visitor may intern a new type during recursive traversal.
#[derive(Debug)]
pub enum TyKind<'a> {
    Unit,
    Bool,
    I32,
    F64,
    Text,
    Named(&'a str, Rc<[Ty]>),
    Param(&'a str),
    Optional(Ty),
    Result(Ty, Ty),
}

#[derive(Debug, Default)]
struct Table {
    ids: HashMap<Key, Ty>,
    keys: Vec<Key>,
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

    pub fn named(&self, def: DefId, args: impl Into<Rc<[Ty]>>) -> Ty {
        self.intern(Key::Named(def, args.into()))
    }

    pub fn param(&self, owner: DefId, name: Symbol) -> Ty {
        self.intern(Key::Param(TypeParamId { owner, name }))
    }

    pub fn result(&self, ok: Ty, err: Ty) -> Ty {
        self.intern(Key::Result(ok, err))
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
            Key::Optional(inner) => self.contains(inner, param),
            Key::Result(a, b) => self.contains(a, param) || self.contains(b, param),
            Key::Named(_, args) => args.iter().any(|a| self.contains(*a, param)),
        }
    }

    pub fn substitute(&self, ty: Ty, subst: &Substitution) -> Ty {
        if subst.is_empty() || ty.0 < Ty::FIRST_COMPOUND {
            return ty;
        }
        let sub = |arg| self.substitute(arg, subst);
        match self.key(ty) {
            Key::Param(_) => subst.get(&ty).copied().unwrap_or(ty),
            Key::Named(def, args) => {
                if args.is_empty() {
                    return ty;
                }
                self.named(def, args.iter().copied().map(sub).collect::<Rc<[_]>>())
            }
            Key::Optional(inner) => self.optional(sub(inner)),
            Key::Result(a, b) => self.result(sub(a), sub(b)),
        }
    }
}

impl Module {
    pub fn kind(&self, ty: Ty) -> TyKind<'_> {
        match ty {
            Ty::UNIT => TyKind::Unit,
            Ty::BOOL => TyKind::Bool,
            Ty::I32 => TyKind::I32,
            Ty::F64 => TyKind::F64,
            Ty::TEXT => TyKind::Text,
            _ => match self.tcx.key(ty) {
                Key::Named(def, args) => TyKind::Named(&self.symbols[def.0], args),
                Key::Param(p) => TyKind::Param(&self.symbols[p.name]),
                Key::Optional(t) => TyKind::Optional(t),
                Key::Result(a, b) => TyKind::Result(a, b),
            },
        }
    }

    pub fn name(&self, ty: Ty) -> &str {
        match self.kind(ty) {
            TyKind::Unit => "Unit",
            TyKind::Bool => "Bool",
            TyKind::I32 => "Int32",
            TyKind::F64 => "Float64",
            TyKind::Text => "String",
            TyKind::Named(n, _) | TyKind::Param(n) => n,
            TyKind::Optional(_) => "Optional",
            TyKind::Result(..) => "Result",
        }
    }

    pub fn args(&self, ty: Ty) -> Rc<[Ty]> {
        match self.kind(ty) {
            TyKind::Named(_, args) => args,
            TyKind::Optional(inner) => Rc::from([inner]),
            TyKind::Result(a, b) => Rc::from([a, b]),
            _ => Rc::from([]),
        }
    }

    pub fn describe(&self, ty: Ty) -> String {
        if let TyKind::Optional(t) = self.kind(ty) {
            return format!("{}?", self.describe(t));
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

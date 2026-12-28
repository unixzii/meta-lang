//! A typed, structured IR shared by all targets.
//!
//! A reference to a member records the *declaring* type. In particular, an
//! inherited method keeps its native binding even when called on a subclass.
mod inline;
mod ty;

pub use inline::expand_inline;
use meta_syntax::Span;
pub use meta_syntax::ast::{Access, Attribute, Binary, Spelling as Ident, Unary};
pub use meta_syntax::{Interner, Symbol};
pub use ty::*;

use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Module {
    pub tcx: std::rc::Rc<TypeContext>,
    pub symbols: Interner,
    pub types: BTreeMap<String, Nominal>,
    pub functions: BTreeMap<String, Function>,
}

impl Module {
    /// Direct and transitive interfaces with all type arguments substituted.
    /// The declaration pass rejects cycles and conflicting specializations.
    pub fn interfaces(&self, ty: &Ty) -> Vec<Ty> {
        let mut result = Vec::new();
        let mut pending = vec![*ty];
        while let Some(next) = pending.pop()
            && let TyKind::Named(name, args) = self.kind(next)
        {
            let data = &self.types[name];
            let subst = data
                .type_params
                .iter()
                .copied()
                .zip(args.iter().copied())
                .collect();
            for interface in &data.interfaces {
                let concrete = self.tcx.substitute(*interface, &subst);
                if !result.contains(&concrete) {
                    pending.push(concrete);
                    result.push(concrete);
                }
            }
        }
        result
    }

    pub fn function(&self, id: &FunctionId) -> &Function {
        match &id.owner {
            Some(owner) => &self.types[owner].methods[&id.name],
            None => &self.functions[&id.name],
        }
    }

    pub fn functions(&self) -> impl Iterator<Item = &Function> {
        self.functions
            .values()
            .chain(self.types.values().flat_map(|t| t.methods.values()))
    }

    pub fn functions_mut(&mut self) -> impl Iterator<Item = &mut Function> {
        self.functions
            .values_mut()
            .chain(self.types.values_mut().flat_map(|t| t.methods.values_mut()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub exported: bool,
    pub external: bool,
    pub open: bool,
    pub access: Access,
    pub native: Option<Attribute>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Struct,
    Class,
    Interface,
    Enum,
}

#[derive(Debug)]
pub struct Nominal {
    pub ty: Ty,
    pub name: Ident,
    pub generics: Vec<String>,
    pub type_params: Vec<Ty>,
    pub kind: Kind,
    pub meta: Metadata,
    pub base: Option<String>,
    pub interfaces: Vec<Ty>,
    pub cases: Vec<String>,
    /// Declaration order is also the order of memberwise constructor arguments.
    pub fields: Vec<Field>,
    pub methods: BTreeMap<String, Function>,
}

impl Nominal {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name.text == name)
    }

    pub fn constructor(&self) -> Option<&Function> {
        self.methods.get(INIT)
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: Ident,
    pub meta: Metadata,
    pub ty: Ty,
    pub mutable: bool,
    pub initial: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: Ident,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FunctionId {
    pub owner: Option<String>,
    pub name: String,
}

/// Internal constructor identity, independent of the surface keyword.
pub const INIT: &str = "<init>";

#[derive(Debug)]
pub struct Function {
    pub id: FunctionId,
    pub name: Ident,
    pub meta: Metadata,
    pub generics: Vec<String>,
    pub type_params: Vec<Ty>,
    pub bounds: BTreeMap<String, Ty>,
    pub inline: bool,
    pub variadic: bool,
    pub overrides: bool,
    pub params: Vec<Param>,
    pub result: Ty,
    pub super_args: Option<Vec<Expr>>,
    pub body: Block,
}

impl Function {
    pub fn is_init(&self) -> bool {
        self.id.name == INIT
    }

    pub fn emitted(&self) -> bool {
        !self.meta.external && (!self.inline || self.meta.exported)
    }
}

/// Generated locals occupy disjoint namespaces from user spellings.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Ord, PartialOrd)]
pub enum LocalId {
    User(Symbol),
    Iterator(u32),
    Temp(usize),
}

impl LocalId {
    pub fn name(self, module: &Module) -> std::borrow::Cow<'_, str> {
        match self {
            Self::User(s) => (&module.symbols[s]).into(),
            Self::Iterator(n) => format!("__metaIterator{n}").into(),
            Self::Temp(n) => format!("__meta{n}").into(),
        }
    }
}

pub type Block = Vec<Stmt>;

#[derive(Clone, Debug)]
pub enum Stmt {
    Local {
        name: LocalId,
        mutable: bool,
        ty: Ty,
        value: Expr,
    },
    Assign {
        target: Expr,
        value: Expr,
    },
    Expr(Expr),
    Return(Option<Expr>),
    If {
        binding: Option<String>,
        condition: Expr,
        yes: Block,
        no: Block,
    },
    While(Expr, Block),
    Switch(Expr, Vec<Arm>),
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Arm {
    pub pattern: Option<String>,
    pub binding: Option<String>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub span: Span,
    pub ty: Ty,
    pub node: Node,
}

#[derive(Clone, Debug)]
pub enum Node {
    Int(i32),
    Float(f64),
    Bool(bool),
    Text(String),
    Null,
    Local(LocalId),
    This,
    Super,
    Case(String),
    Field {
        receiver: Box<Expr>,
        owner: String,
        name: String,
    },
    Call {
        target: Target,
        receiver: Option<Box<Expr>>,
        args: Vec<Expr>,
        /// Concrete arguments of generic functions, in declaration order.
        types: Vec<Ty>,
    },
    Unary(Unary, Box<Expr>),
    Binary(Binary, Box<Expr>, Box<Expr>),
    Coerce(Box<Expr>),
    /// Evaluate bindings once, in order, only when the surrounding expression runs.
    Scope(Vec<(LocalId, Expr)>, Box<Expr>),
}

#[derive(Clone, Debug)]
pub enum Target {
    Function(FunctionId),
    Construct,
    Builtin(Builtin),
}

/// Operations whose meaning must agree across host standard libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Min,
    Max,
    SameIdentity,
    ToFloat,
    IsEmpty,
    ScalarCount,
    Utf8Count,
    StartsWith,
    EndsWith,
    Contains,
    SliceScalars,
    Ok,
    Err,
}

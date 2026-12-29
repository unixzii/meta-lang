//! A typed, structured IR shared by all targets.
//!
//! A reference to a member records the *declaring* type. In particular, an
//! inherited method keeps its native binding even when called on a subclass.
mod inline;
mod operator;
mod ty;

pub use inline::expand_inline;
use meta_syntax::Span;
pub use meta_syntax::ast::{Access, Attribute, Binary, Spelling as Ident, Unary};
use meta_syntax::{Arena, Id, ListId};
pub use meta_syntax::{Interner, Symbol};
pub use operator::*;
use std::rc::Rc;
pub use ty::*;

use std::collections::BTreeMap;

#[derive(Default, Debug)]
pub struct Module {
    pub tcx: std::rc::Rc<TypeContext>,
    pub symbols: Interner,
    pub types: BTreeMap<String, Nominal>,
    pub functions: Functions,
}

impl Module {
    /// Direct and transitive interfaces with all type arguments substituted.
    /// The declaration pass rejects cycles and conflicting specializations.
    pub fn interfaces(&self, ty: &Ty) -> Vec<Ty> {
        let mut result = Vec::new();
        // Lookup follows the bound, but parent arguments can project types
        // from the original receiver (for example Base<Child.Item>).
        let mut pending = vec![self.bound(*ty)];
        while let Some(next) = pending.pop()
            && let TyKind::Named(name, _) = self.kind(next)
        {
            let data = &self.types[name];
            let subst = self.member_subst(next, *ty);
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
            Some(owner) => &self.types[owner].methods.overloads(&id.name)[id.index],
            None => &self.functions.overloads(&id.name)[id.index],
        }
    }

    /// Match a specialized interface requirement or a native base method
    /// against its implementation, independent of parameter names.
    pub fn implementation<'a>(
        &self,
        data: &'a Nominal,
        required: &Function,
        subst: &Substitution,
    ) -> Option<&'a Function> {
        data.methods.overloads(&required.id.name).iter().find(|f| {
            if required.type_params.len() != f.type_params.len() {
                return false;
            }
            let mut subst = subst.clone();
            subst.extend(
                required
                    .type_params
                    .iter()
                    .copied()
                    .zip(f.type_params.iter().copied()),
            );
            f.params.iter().map(|p| (p.inout, p.ty)).eq(required
                .params
                .iter()
                .map(|p| (p.inout, self.tcx.substitute(p.ty, &subst))))
        })
    }

    pub fn payload_types(&self, ty: Ty, index: usize) -> Vec<Ty> {
        let data = &self.types[self.name(ty)];
        let subst = data
            .type_params
            .iter()
            .copied()
            .zip(self.args(ty).iter().copied())
            .collect();
        data.cases[index]
            .fields
            .iter()
            .map(|p| self.tcx.substitute(p.ty, &subst))
            .collect()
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
    pub operator: Option<Operator>,
    pub js_name: Option<String>,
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
    /// One plan per initializer, including the implicit zero-argument init.
    pub initializers: Vec<Initialization>,
    pub ty: Ty,
    pub name: Ident,
    pub generics: Vec<String>,
    pub type_params: Vec<Ty>,
    pub kind: Kind,
    pub meta: Metadata,
    pub base: Option<String>,
    pub interfaces: Vec<Ty>,
    pub associated: BTreeMap<String, Associated>,
    pub cases: Vec<EnumCase>,
    /// Declaration order is also the order of memberwise constructor arguments.
    pub fields: Vec<Field>,
    pub methods: Functions,
    pub operators: BTreeMap<Operator, Vec<OperatorBinding>>,
}

#[derive(Debug)]
pub struct Associated {
    pub name: Ident,
    /// A projection for an interface requirement, the actual type for a witness.
    pub ty: Ty,
    pub bound: Option<Ty>,
}

#[derive(Debug)]
pub struct EnumCase {
    pub name: Ident,
    pub fields: Vec<Payload>,
}

#[derive(Debug)]
pub struct Payload {
    pub label: Option<String>,
    pub ty: Ty,
}

impl EnumCase {
    /// Stable property names for hosts without positional associated values.
    pub fn key(&self, index: usize) -> std::borrow::Cow<'_, str> {
        match &self.fields[index].label {
            Some(label) => label.into(),
            None if self.fields.len() == 1 => "value".into(),
            None => format!("value{index}").into(),
        }
    }
}

impl Nominal {
    pub fn has_payload(&self) -> bool {
        self.cases.iter().any(|case| !case.fields.is_empty())
    }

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
}

#[derive(Debug, Default)]
pub struct Initialization {
    pub pool: ExprPool,
    pub fields: Vec<Expr>,
    pub super_call: Option<(Rc<FunctionId>, Vec<Expr>)>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub inout: bool,
    pub name: Ident,
    pub ty: Ty,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FunctionId {
    pub owner: Option<String>,
    pub name: String,
    /// Position in the declaring scope's overload set. Never used for ranking.
    pub index: usize,
}

/// Keep the whole overload set available until the call site is typed.
#[derive(Debug, Default)]
pub struct Functions(BTreeMap<String, Vec<Function>>);

impl Functions {
    pub fn insert(&mut self, mut f: Function) {
        let group = self.0.entry(f.id.name.clone()).or_default();
        Rc::make_mut(&mut f.id).index = group.len();
        group.push(f);
    }

    pub fn overloads(&self, name: &str) -> &[Function] {
        self.0.get(name).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn groups(&self) -> impl Iterator<Item = &[Function]> {
        self.0.values().map(Vec::as_slice)
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn get(&self, name: &str) -> Option<&Function> {
        match self.overloads(name) {
            [only] => Some(only),
            _ => None,
        }
    }

    pub fn declaration(&self, name: &str, span: Span) -> &Function {
        self.overloads(name)
            .iter()
            .find(|f| f.name.span == span)
            .expect("collected declaration")
    }

    pub fn definition_mut(&mut self, id: &FunctionId) -> &mut Function {
        &mut self.0.get_mut(&id.name).unwrap()[id.index]
    }

    pub fn values(&self) -> impl Iterator<Item = &Function> {
        self.0.values().flatten()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Function> {
        self.0.values_mut().flatten()
    }
}

impl std::ops::Index<&str> for Functions {
    type Output = Function;

    fn index(&self, name: &str) -> &Self::Output {
        self.get(name).expect("expected a single function")
    }
}

/// Internal constructor identity, independent of the surface keyword.
pub const INIT: &str = "<init>";

#[derive(Debug)]
pub struct Function {
    pub id: Rc<FunctionId>,
    pub pool: ExprPool,
    pub name: Ident,
    pub meta: Metadata,
    pub generics: Vec<String>,
    pub type_params: Vec<Ty>,
    pub bounds: BTreeMap<String, Ty>,
    pub inline: bool,
    pub mutating: bool,
    pub is_async: bool,
    pub variadic: bool,
    pub overrides: bool,
    pub params: Vec<Param>,
    pub result: Ty,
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
    /// A callback can mutate this binding between reads in an inline body.
    Mutable(Symbol),
    Inout(Symbol),
    Capture(u32),
    Iterator(u32),
    Pattern(u32, u32),
    Temp(usize),
}

impl LocalId {
    pub fn name(self, module: &Module) -> std::borrow::Cow<'_, str> {
        match self {
            Self::User(s) | Self::Mutable(s) | Self::Inout(s) => (&module.symbols[s]).into(),
            Self::Capture(n) => format!("__metaCapture{n}").into(),
            Self::Pattern(file, pos) => format!("__metaPattern{file}_{pos}").into(),
            Self::Iterator(n) => format!("__metaIterator{n}").into(),
            Self::Temp(n) => format!("__meta{n}").into(),
        }
    }
}

pub type ExprId = Id<Expr>;

/// Each function owns its own pool. A rewriting pass builds a fresh pool
/// only for affected bodies, then drops the entire previous generation.
#[derive(Default, Clone, Debug)]
pub struct ExprPool {
    pub nodes: Arena<Expr>,
    pub patterns: Arena<Pattern>,
    pub types: Arena<Ty>,
    pub needs_inline: bool,
}

/// A position in a single expression pool before speculative type checking.
pub struct PoolCheckpoint {
    nodes: usize,
    patterns: usize,
    types: usize,
    needs_inline: bool,
}

impl ExprPool {
    pub fn checkpoint(&self) -> PoolCheckpoint {
        PoolCheckpoint {
            nodes: self.nodes.as_slice().len(),
            patterns: self.patterns.as_slice().len(),
            types: self.types.as_slice().len(),
            needs_inline: self.needs_inline,
        }
    }

    /// Keep arena capacity for the next trial. Only committed expressions
    /// should contribute calls and captures to later compiler passes.
    pub fn rewind(&mut self, checkpoint: PoolCheckpoint) {
        self.nodes.rewind(checkpoint.nodes);
        self.patterns.rewind(checkpoint.patterns);
        self.types.rewind(checkpoint.types);
        self.needs_inline = checkpoint.needs_inline;
    }

    /// Does evaluating this expression suspend? A closure body runs later,
    /// but its capture initializers are evaluated in the enclosing scope.
    pub fn suspends(&self, expr: &Expr) -> bool {
        self.any_evaluated(expr, &|node| {
            matches!(node, Node::Call { awaited: true, .. })
        })
    }

    /// Walk the expressions evaluated now, skipping nested closure bodies.
    pub fn any_evaluated(&self, expr: &Expr, test: &impl Fn(&Node) -> bool) -> bool {
        if test(&expr.node) {
            return true;
        }
        let child = |id| self.any_evaluated(&self.nodes[id], test);
        match &expr.node {
            Node::Switch(value, arms) => {
                child(*value)
                    || arms
                        .iter()
                        .any(|arm| arm.guard.is_some_and(child) || child(arm.body))
            }
            Node::Call { receiver, args, .. } => {
                receiver.is_some_and(child)
                    || self.nodes[*args]
                        .iter()
                        .any(|arg| self.any_evaluated(arg, test))
            }
            Node::Closure(c) => c.captures.iter().any(|entry| child(entry.value)),
            Node::Unary(_, id) | Node::Coerce(id) | Node::Field { receiver: id, .. } => child(*id),
            Node::Binary(_, lhs, rhs) => child(*lhs) || child(*rhs),
            Node::Scope(bindings, body) => {
                bindings
                    .iter()
                    .any(|(_, arg)| self.any_evaluated(arg, test))
                    || child(*body)
            }
            _ => false,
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
        value: ExprId,
    },
    Assign {
        target: ExprId,
        /// Compound updates evaluate a potentially indexed location just once.
        op: Option<Binary>,
        value: ExprId,
    },
    Expr(ExprId),
    Return(Option<ExprId>),
    If {
        binding: Option<String>,
        condition: ExprId,
        yes: Block,
        no: Block,
    },
    While(ExprId, Block),
    Switch {
        value: ExprId,
        arms: Vec<Arm>,
        conditional: bool,
    },
    Break,
    Continue,
}

#[derive(Clone, Debug)]
pub struct Arm<B = Block> {
    pub pattern: Id<Pattern>,
    pub guard: Option<ExprId>,
    pub body: B,
}

#[derive(Clone, Debug)]
pub struct Pattern {
    pub ty: Ty,
    pub kind: PatternKind,
}

#[derive(Clone, Debug)]
pub enum PatternKind {
    Any,
    Bind(LocalId),
    Test(Test, ListId<Pattern>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Test {
    Case(usize),
    Bool(bool),
    Int(i32),
    Text(String),
    Null,
    Present,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub span: Span,
    pub ty: Ty,
    pub node: Node,
}

/// Initializers are evaluated in the enclosing pool. The body owns a new
/// pool and control-flow scope, just like a named function.
#[derive(Clone, Debug)]
pub struct Closure {
    pub captures: Vec<Capture>,
    pub params: Vec<Symbol>,
    pub pool: ExprPool,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub struct Capture {
    pub name: LocalId,
    pub weak: bool,
    pub value: ExprId,
}

#[derive(Clone, Debug)]
pub enum Node {
    Switch(ExprId, Box<[Arm<ExprId>]>),
    Closure(Box<Closure>),
    FunctionRef(Rc<FunctionId>),
    WeakRead(LocalId),
    Int(i32),
    Float(f64),
    Bool(bool),
    Text(String),
    Null,
    Local(LocalId),
    This,
    Super,
    Field {
        receiver: ExprId,
        owner: Symbol,
        name: Symbol,
    },
    Call {
        /// After checking, every suspending call has exactly one explicit await.
        awaited: bool,
        target: Target,
        receiver: Option<ExprId>,
        args: ListId<Expr>,
        /// Concrete arguments of generic functions, in declaration order.
        types: ListId<Ty>,
    },
    Unary(Unary, ExprId),
    Binary(Binary, ExprId, ExprId),
    Coerce(ExprId),
    /// Evaluate bindings once, in order, only when the surrounding expression runs.
    Scope(Vec<(LocalId, Expr)>, ExprId),
}

#[derive(Clone, Debug)]
pub enum Target {
    /// The receiver evaluates to a function value.
    Indirect,
    Function(Rc<FunctionId>),
    /// Reads call the getter. A writable path can use the paired setter.
    Index(Rc<WritableIndex>),
    Construct(usize),
    /// Index in the result type’s declaration-ordered case table.
    Case(usize),
    Builtin(Builtin),
}

impl Target {
    pub fn function(&self) -> Option<&Rc<FunctionId>> {
        match self {
            Self::Function(id) => Some(id),
            Self::Index(pair) => Some(&pair.get),
            _ => None,
        }
    }
}

/// Operations whose meaning must agree across host standard libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Min,
    Max,
    SameIdentity,
    ToFloat64,
    ToFloat32,
    ToInt32,
    ToUInt8,
    IsEmpty,
    ScalarCount,
    Utf8Count,
    StartsWith,
    EndsWith,
    Contains,
    SliceScalars,
}

//! Source-level nodes. Name resolution and type inference happen in meta-sema.
use crate::{Arena, Id, Interner, ListId, Span, Symbol};

#[derive(Debug, Copy, Clone)]
pub struct Ident {
    pub symbol: Symbol,
    pub span: Span,
}

impl Ident {
    pub fn spelling(self, names: &Interner) -> Spelling {
        Spelling {
            text: names[self.symbol].to_owned(),
            span: self.span,
        }
    }
}

/// Text retained for host bindings, import paths and public declarations.
#[derive(Debug, Clone)]
pub struct Spelling {
    pub text: String,
    pub span: Span,
}

/// Unspellable by a user. Function arguments store the result last.
pub const FUNCTION_TYPE: &str = "<function>";

#[derive(Debug, Clone)]
pub struct Type {
    pub is_async: bool,
    pub name: Ident,
    pub args: Vec<Type>,
    pub members: Vec<Ident>,
    pub optional: bool,
}

#[derive(Debug, Default)]
pub struct Module {
    pub symbols: Interner,
    pub imports: Vec<Spelling>,
    pub items: Vec<Declaration>,
}

/// Nested methods and field initializers share their declaration's storage.
#[derive(Debug)]
pub struct Declaration {
    pub item: Item,
    pub tree: Tree,
}

impl std::ops::Deref for Declaration {
    type Target = Item;
    fn deref(&self) -> &Item {
        &self.item
    }
}

#[derive(Default, Debug)]
pub struct Tree {
    pub exprs: Arena<Expr>,
    pub statements: Arena<Stmt>,
    pub arguments: Arena<Argument>,
    pub types: Arena<Type>,
    pub strings: Arena<String>,
    pub closures: Arena<Closure>,
    pub patterns: Arena<Pattern>,
}

#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    pub attributes: Vec<Attribute>,
    pub requirements: Vec<(Ident, Ident)>,
    pub export: bool,
    pub external: bool,
    pub inline: bool,
    pub mutating: bool,
    pub is_async: bool,
    pub open: bool,
    pub overriding: bool,
    pub access: Access,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    Public,
    Protected,
    Private,
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: Spelling,
    pub value: Spelling,
    pub options: Vec<(Spelling, Spelling)>,
}

#[derive(Debug, Clone)]
pub struct TypeParameter {
    pub name: Ident,
    pub bound: Option<Type>,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub name: Ident,
    pub modifiers: Modifiers,
    pub generics: Vec<TypeParameter>,
    pub kind: ItemKind,
}

#[derive(Debug, Clone)]
pub enum ItemKind {
    Function(Function),
    Nominal(Nominal),
    Enum(Vec<EnumCase>),
}

#[derive(Debug, Clone)]
pub struct EnumCase {
    pub name: Ident,
    pub fields: Vec<(Option<Ident>, Type)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Struct,
    Class,
    Interface,
}

#[derive(Debug, Clone)]
pub struct Nominal {
    pub kind: Kind,
    pub bases: Vec<Type>,
    pub associated: Vec<Associated>,
    pub fields: Vec<Field>,
    pub methods: Vec<Item>,
}

#[derive(Debug, Clone)]
pub struct Associated {
    pub name: Ident,
    /// A constraint in an interface, a definition in a concrete type.
    pub ty: Option<Type>,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: Ident,
    pub modifiers: Modifiers,
    pub mutable: bool,
    pub ty: Type,
    pub initial: Option<ExprId>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub inout: bool,
    pub name: Ident,
    pub ty: Type,
}

#[derive(Debug, Clone)]
pub struct Function {
    pub initializer: bool,
    pub variadic: bool,
    pub params: Vec<Param>,
    pub result: Option<Type>,
    /// Present only for a designated initializer that delegates to a base class.
    pub super_args: Option<ListId<Argument>>,
    pub body: Option<Block>,
}

pub type Block = ListId<Stmt>;
pub type ExprId = Id<Expr>;

#[derive(Debug, Clone)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Local {
        name: Ident,
        mutable: bool,
        ty: Option<Id<Type>>,
        value: ExprId,
    },
    Assign {
        target: ExprId,
        op: Option<Binary>,
        value: ExprId,
    },
    Expr(ExprId),
    Return(Option<ExprId>),
    If {
        binding: Option<Ident>,
        condition: ExprId,
        yes: Block,
        no: Block,
    },
    While(ExprId, Block),
    For(Ident, ExprId, Block),
    Switch(ExprId, Vec<Arm>),
    IfCase(ExprId, Vec<Arm>),
    Break,
    Continue,
}

#[derive(Debug, Clone)]
pub struct Arm<B = Block> {
    pub span: Span,
    pub pattern: Id<Pattern>,
    pub guard: Option<ExprId>,
    pub body: B,
}

#[derive(Debug, Clone)]
pub struct Pattern {
    pub span: Span,
    pub kind: PatternKind,
}

#[derive(Debug, Clone)]
pub enum PatternKind {
    Any,
    Bind(Ident),
    Bool(bool),
    Int(i32),
    Text(Id<String>),
    Null,
    Case(Ident, Option<Vec<(Option<Ident>, Id<Pattern>)>>),
}

#[derive(Debug, Clone)]
pub struct Argument {
    pub inout: bool,
    pub label: Option<Ident>,
    pub value: ExprId,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Debug, Clone)]
pub struct Capture {
    pub name: Ident,
    pub receiver: bool,
    pub weak: bool,
    pub value: ExprId,
}

#[derive(Debug, Clone)]
pub struct Closure {
    pub is_async: bool,
    pub captures: Vec<Capture>,
    pub params: Vec<(Ident, Option<Type>)>,
    pub body: Block,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Switch(ExprId, Box<[Arm<ExprId>]>),
    Await(ExprId),
    Closure(Id<Closure>),
    Integer(f64),
    Float(f64),
    Bool(bool),
    String(Id<String>),
    Null,
    This,
    Super,
    Name(Symbol),
    ImplicitCase(Ident),
    Specialized(Symbol, ListId<Type>),
    Member(ExprId, Ident),
    Index(ExprId, ExprId),
    Call {
        callee: ExprId,
        types: ListId<Type>,
        args: ListId<Argument>,
    },
    Unary(Unary, ExprId),
    Binary(Binary, ExprId, ExprId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unary {
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Coalesce,
}

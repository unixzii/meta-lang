//! Source-level nodes. Name resolution and type inference happen in meta-sema.
use crate::{Interner, Span, Symbol};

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

#[derive(Debug, Clone)]
pub struct Type {
    pub name: Ident,
    pub args: Vec<Type>,
    pub optional: bool,
}

#[derive(Debug, Default)]
pub struct Module {
    pub symbols: Interner,
    pub imports: Vec<Spelling>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    pub attributes: Vec<Attribute>,
    pub export: bool,
    pub external: bool,
    pub inline: bool,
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
    Enum(Vec<Ident>),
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
    pub fields: Vec<Field>,
    pub methods: Vec<Item>,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: Ident,
    pub modifiers: Modifiers,
    pub mutable: bool,
    pub ty: Type,
    pub initial: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Param {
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
    pub super_args: Option<Vec<Argument>>,
    pub body: Option<Block>,
}

pub type Block = Vec<Stmt>;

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
        ty: Option<Type>,
        value: Expr,
    },
    Assign {
        target: Expr,
        op: Option<Binary>,
        value: Expr,
    },
    Expr(Expr),
    Return(Option<Expr>),
    If {
        binding: Option<Ident>,
        condition: Expr,
        yes: Block,
        no: Block,
    },
    While(Expr, Block),
    For(Ident, Expr, Block),
    Switch(Expr, Vec<Arm>),
    Break,
    Continue,
}

#[derive(Debug, Clone)]
pub struct Arm {
    pub span: Span,
    pub pattern: Option<Ident>,
    pub binding: Option<Ident>,
    pub body: Block,
}

#[derive(Debug, Clone)]
pub struct Argument {
    pub label: Option<Ident>,
    pub value: Expr,
}

#[derive(Debug, Clone)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    Integer(String),
    Float(String),
    Bool(bool),
    String(String),
    Null,
    This,
    Super,
    Name(Symbol),
    Member(Box<Expr>, Ident),
    Index(Box<Expr>, Box<Expr>),
    Call {
        callee: Box<Expr>,
        types: Vec<Type>,
        args: Vec<Argument>,
    },
    Unary(Unary, Box<Expr>),
    Binary(Binary, Box<Expr>, Box<Expr>),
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

//! Overloadable syntax. Operators resolve to ordinary calls before emission.
use crate::{Binary, FunctionId, Ty};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Operator {
    IndexGet,
    IndexSet,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Negate,
    Equal,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
}

impl Operator {
    pub fn binary(binary: Binary) -> Option<Self> {
        Some(match binary {
            Binary::Add => Self::Add,
            Binary::Sub => Self::Subtract,
            Binary::Mul => Self::Multiply,
            Binary::Div => Self::Divide,
            Binary::Rem => Self::Remainder,
            Binary::Eq | Binary::Ne => Self::Equal,
            Binary::Lt => Self::Less,
            Binary::Le => Self::LessEqual,
            Binary::Gt => Self::Greater,
            Binary::Ge => Self::GreaterEqual,
            _ => return None,
        })
    }

    pub fn spelling(self) -> &'static str {
        match self {
            Self::IndexGet => "[]",
            Self::IndexSet => "[]=",
            Self::Add => "+",
            Self::Subtract | Self::Negate => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Equal => "==",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
        }
    }

    pub fn arity(self) -> usize {
        match self {
            Self::Negate => 0,
            Self::IndexSet => 2,
            _ => 1,
        }
    }

    pub fn lookup(spelling: &str, arity: usize) -> Option<Self> {
        [
            Self::IndexGet,
            Self::IndexSet,
            Self::Add,
            Self::Subtract,
            Self::Multiply,
            Self::Divide,
            Self::Remainder,
            Self::Negate,
            Self::Equal,
            Self::Less,
            Self::Greater,
            Self::LessEqual,
            Self::GreaterEqual,
        ]
        .into_iter()
        .find(|op| op.spelling() == spelling && op.arity() == arity)
    }
}

#[derive(Debug, Clone)]
pub struct OperatorBinding {
    /// The declaring type as seen from the type providing the operator.
    pub receiver: Ty,
    pub method: Rc<FunctionId>,
    /// A getter is a writable location only when there is a matching setter.
    pub writable: Option<Rc<WritableIndex>>,
}

/// One pair per operator table, shared by all uses of the same subscript.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WritableIndex {
    pub owner: String,
    pub get: Rc<FunctionId>,
    pub set: Rc<FunctionId>,
}

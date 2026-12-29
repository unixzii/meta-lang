//! Target-independent syntax, source locations and diagnostics for Meta.
pub mod ast;
mod lexer;
mod parser;

pub use meta_core::*;
pub use parser::{parse, parse_into, parse_library};

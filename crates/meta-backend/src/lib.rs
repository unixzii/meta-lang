//! The contract between the compiler driver and source-generating backends.
mod bindings;
mod writer;

pub use bindings::*;
pub use writer::*;

use meta_ir::{Binary, Module};
use meta_syntax::Result;

pub struct Output {
    /// A file name relative to the driver's output directory.
    pub name: String,
    pub contents: String,
    /// The same companion can serve several host file extensions.
    pub companion: (&'static str, &'static str),
}

pub trait Backend {
    /// Also the active identifier in a conditional compilation directive.
    fn name(&self) -> &'static str;

    /// Validate target bindings and generate in memory before writing any files.
    fn generate(&self, module: &Module, name: &str) -> Result<Vec<Output>>;
}

pub fn operator(op: Binary) -> &'static str {
    use Binary::*;
    match op {
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Rem => "%",
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Le => "<=",
        Gt => ">",
        Ge => ">=",
        And => "&&",
        Or => "||",
        Coalesce => "??",
    }
}

pub fn generic_list(args: &[String]) -> String {
    if args.is_empty() {
        String::new()
    } else {
        format!("<{}>", args.join(", "))
    }
}

/// Emit the common string escapes; the two targets differ on scalar notation.
pub fn quoted(value: &str, escape: impl Fn(char) -> String) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => out.push_str(&escape(c)),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

//! Target-independent syntax, source locations and diagnostics for Meta.
pub mod ast;
mod lexer;
mod parser;

use std::fmt;
use std::path::PathBuf;

pub use parser::parse;

/// A byte range in one UTF-8 source file. Offsets survive conditional compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub file: u32,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn through(self, last: Span) -> Self {
        debug_assert_eq!(self.file, last.file);
        Self {
            end: last.end,
            ..self
        }
    }

    pub fn error(self, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span: self,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Source {
    pub path: PathBuf,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}

impl Diagnostic {
    pub fn render(&self, sources: &[Source]) -> String {
        let Some(file) = sources.get(self.span.file as usize) else {
            return self.to_string();
        };
        let start = (self.span.start as usize).min(file.text.len());
        let before = &file.text[..start];
        let line = before.bytes().filter(|b| *b == b'\n').count() + 1;
        let offset = before.rfind('\n').map_or(0, |i| i + 1);
        let column = file.text[offset..start].chars().count() + 1;
        let text = file.text[offset..].lines().next().unwrap_or("");
        let width = file.text[start..(self.span.end as usize).min(file.text.len())]
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .count()
            .max(1);
        let padding: String = file.text[offset..start]
            .chars()
            .map(|ch| if ch == '\t' { '\t' } else { ' ' })
            .collect();
        format!(
            "{}:{line}:{column}: {self}\n{line} | {text}\n{} | {padding}{}",
            file.path.display(),
            " ".repeat(line.to_string().len()),
            "^".repeat(width)
        )
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error: {}", self.message)
    }
}

impl std::error::Error for Diagnostic {}

pub type Result<T> = std::result::Result<T, Diagnostic>;

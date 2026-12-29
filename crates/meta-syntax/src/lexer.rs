use crate::{Diagnostic, Result, Span};

macro_rules! tokens {
    ($( $kind:ident => $spelling:literal ),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum TokenKind {
            $( $kind, )+
            Ident, Integer, Float, String, InactiveNative, Eof,
        }

        impl TokenKind {
            pub fn spelling(self) -> &'static str {
                match self {
                    $( Self::$kind => $spelling, )+
                    Self::Ident => "identifier",
                    Self::Integer => "integer literal",
                    Self::Float => "floating-point literal",
                    Self::String => "string literal",
                    Self::InactiveNative => "inactive native binding",
                    Self::Eof => "end of file",
                }
            }

            fn fixed(text: &str) -> Option<Self> {
                match text {
                    $( $spelling => Some(Self::$kind), )+
                    _ => None,
                }
            }
        }
    };
}

// Keep source spellings out of the parser, type checker and emitters.
tokens! {
    Import => "import", Export => "export", Static => "static", Inline => "inline",
    Open => "open", Override => "override", Private => "private", Protected => "protected",
    Data => "data", Class => "class", Interface => "interface", Enum => "enum", Func => "func", Init => "init",
    Type => "type", Amp => "&",
    Async => "async", Await => "await",
    Weak => "weak", Let => "let", Var => "var", This => "this", Super => "super", Return => "return",
    If => "if", Else => "else", While => "while", For => "for", In => "in",
    Switch => "switch", Case => "case", Default => "default", Where => "where",
    Break => "break", Continue => "continue", True => "true", False => "false", Null => "null",
    LParen => "(", RParen => ")", LBrace => "{", RBrace => "}", LBracket => "[", RBracket => "]",
    Comma => ",", Dot => ".", Ellipsis => "...", Colon => ":", Semi => ";", At => "@", Question => "?",
    Arrow => "->", Assign => "=", Plus => "+", Minus => "-", Star => "*", Slash => "/", Percent => "%",
    PlusEq => "+=", MinusEq => "-=", StarEq => "*=", SlashEq => "/=", PercentEq => "%=",
    Lt => "<", Le => "<=", Gt => ">", Ge => ">=", Eq => "==", Ne => "!=",
    Bang => "!", And => "&&", Or => "||", Coalesce => "??",
}

#[derive(Debug, Clone, Copy)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub literal: u32,
}

struct Branch {
    start: Span,
    parent: bool,
    matched: bool,
    has_else: bool,
}

#[derive(Default)]
struct Conditions {
    stack: Vec<Branch>,
    active: bool,
}

impl Conditions {
    fn directive(&mut self, span: Span, line: &str, target: &str) -> Result<()> {
        let mut words = line.split("//").next().unwrap_or("").split_whitespace();
        let directive = words.next().unwrap_or("");
        let name = words.next();
        let needs_target = matches!(directive, "#if" | "#elseif");
        if words.next().is_some()
            || name.is_some() != needs_target
            || name.is_some_and(|s| !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        {
            return Err(span.error("invalid conditional directive"));
        }
        let selected = name == Some(target);
        match directive {
            "#if" => {
                self.stack.push(Branch {
                    start: span,
                    parent: self.active,
                    matched: selected,
                    has_else: false,
                });
                self.active &= selected;
            }
            "#elseif" | "#else" => {
                let branch = self
                    .stack
                    .last_mut()
                    .ok_or_else(|| span.error("conditional branch without #if"))?;
                if branch.has_else {
                    return Err(span.error("unexpected branch after #else"));
                }
                branch.has_else = directive == "#else";
                self.active = branch.parent && !branch.matched && (branch.has_else || selected);
                branch.matched |= selected;
            }
            "#endif" => {
                self.active = self
                    .stack
                    .pop()
                    .ok_or_else(|| span.error("#endif without #if"))?
                    .parent;
            }
            _ => return Err(span.error("unknown conditional directive")),
        }
        Ok(())
    }
}

// Inactive source need not be valid for this target. Only scan annotation
// boundaries, retaining a skipped native binding until a declaration consumes it.
#[derive(Default)]
struct SkippedAttributes {
    native: Option<Span>,
    arguments: bool,
    comment: bool,
}

impl SkippedAttributes {
    fn line(&mut self, mut rest: &str, span: Span) {
        loop {
            if self.comment {
                let Some((_, tail)) = rest.split_once("*/") else {
                    return;
                };
                self.comment = false;
                rest = tail;
            }
            rest = rest.trim_start();
            if rest.is_empty() || rest.starts_with("//") {
                return;
            }
            if let Some(tail) = rest.strip_prefix("/*") {
                self.comment = true;
                rest = tail;
                continue;
            }
            if !self.arguments {
                let Some(attr) = rest.strip_prefix('@') else {
                    self.native = None;
                    return;
                };
                let Some((name, tail)) = attr.split_once('(') else {
                    return;
                };
                if name.trim() == "native" {
                    self.native = Some(span);
                }
                rest = tail;
                self.arguments = true;
            }
            let mut quoted = false;
            let mut chars = rest.chars();
            while let Some(ch) = chars.next() {
                match ch {
                    '\\' if quoted => {
                        chars.next();
                    }
                    '"' => quoted = !quoted,
                    ')' if !quoted => {
                        self.arguments = false;
                        break;
                    }
                    '/' if !quoted && chars.as_str().starts_with('/') => return,
                    _ => {}
                }
            }
            rest = chars.as_str();
        }
    }
}

pub fn lex(file: usize, source: &str, target: &str) -> Result<(Vec<Token>, Vec<String>)> {
    let file = u32::try_from(file).map_err(|_| Span::default().error("too many source files"))?;
    if source.len() > u32::MAX as usize {
        return Err(Span {
            file,
            ..Span::default()
        }
        .error("source file exceeds 32-bit byte offsets"));
    }
    let mut literals = Vec::new();
    let mut tokens = Vec::new();
    let mut conditions = Conditions {
        active: true,
        ..Default::default()
    };
    let mut comment = None;
    let mut offset = 0;
    let mut skipped = SkippedAttributes::default();
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        let start = offset;
        offset += line.len();
        if comment.is_none() && trimmed.starts_with('#') {
            let span = Span {
                file,
                start: (offset - trimmed.len()) as u32,
                end: offset as u32,
            };
            conditions.directive(span, trimmed, target)?;
            continue;
        }
        if !conditions.active {
            skipped.line(
                trimmed,
                Span {
                    file,
                    start: start as u32,
                    end: offset as u32,
                },
            );
            continue;
        }
        if let Some(span) = std::mem::take(&mut skipped).native {
            tokens.push(Token {
                kind: TokenKind::InactiveNative,
                span,
                literal: 0,
            });
        }
        let mut pos = start;
        while pos < offset {
            let rest = &source[pos..offset];
            if comment.is_some() {
                if let Some(end) = rest.find("*/") {
                    comment = None;
                    pos += end + 2;
                    continue;
                }
                break;
            }
            let start = pos;
            let span = |end| Span {
                file,
                start: start as u32,
                end: end as u32,
            };
            let first = rest.as_bytes()[0];
            let kind = match first {
                c if c.is_ascii_whitespace() => {
                    pos += 1;
                    continue;
                }
                b'/' if rest.starts_with("//") => break,
                b'/' if rest.starts_with("/*") => {
                    comment = Some(span(pos + 2));
                    pos += 2;
                    continue;
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    pos += rest
                        .bytes()
                        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                        .count();
                    TokenKind::fixed(&source[start..pos]).unwrap_or(TokenKind::Ident)
                }
                b'0'..=b'9' => {
                    let bytes = source.as_bytes();
                    while pos < offset && bytes[pos].is_ascii_digit() {
                        pos += 1;
                    }
                    let mut kind = TokenKind::Integer;
                    if bytes.get(pos) == Some(&b'.')
                        && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit)
                    {
                        kind = TokenKind::Float;
                        pos += 1;
                        while pos < offset && bytes[pos].is_ascii_digit() {
                            pos += 1;
                        }
                    }
                    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
                        kind = TokenKind::Float;
                        pos += 1;
                        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
                            pos += 1;
                        }
                        if !bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                            return Err(span(pos).error("expected digits after exponent"));
                        }
                        while pos < offset && bytes[pos].is_ascii_digit() {
                            pos += 1;
                        }
                    }
                    kind
                }
                b'"' => {
                    let (text, len) = string(rest, |msg| span(start + 1).error(msg))?;
                    pos += len;
                    tokens.push(Token {
                        kind: TokenKind::String,
                        literal: literals.len() as u32,
                        span: span(pos),
                    });
                    literals.push(text);
                    continue;
                }
                _ => {
                    let (kind, len) = [3, 2, 1]
                        .into_iter()
                        .find_map(|n| {
                            rest.get(..n)
                                .and_then(TokenKind::fixed)
                                .map(|kind| (kind, n))
                        })
                        .ok_or_else(|| {
                            span(start + rest.chars().next().unwrap().len_utf8())
                                .error("unexpected character")
                        })?;
                    pos += len;
                    kind
                }
            };
            tokens.push(Token {
                kind,
                span: span(pos),
                literal: 0,
            });
        }
    }
    if let Some(span) = comment {
        return Err(span.error("unclosed block comment"));
    }
    if let Some(branch) = conditions.stack.last() {
        return Err(branch.start.error("missing #endif"));
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            file,
            start: offset as u32,
            end: offset as u32,
        },
        literal: 0,
    });
    Ok((tokens, literals))
}

fn string(rest: &str, error: impl Fn(&str) -> Diagnostic) -> Result<(String, usize)> {
    let mut chars = rest.char_indices().skip(1);
    let mut out = String::new();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => return Ok((out, i + 1)),
            '\n' | '\r' => break,
            '\\' => match chars.next().map(|(_, c)| c) {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some(c @ ('"' | '\\')) => out.push(c),
                Some('u') if matches!(chars.next(), Some((_, '{'))) => {
                    let mut digits = String::new();
                    loop {
                        match chars.next() {
                            Some((_, '}')) => break,
                            Some((_, c)) if c.is_ascii_hexdigit() && digits.len() < 6 => {
                                digits.push(c)
                            }
                            _ => return Err(error("expected a Unicode scalar in braces")),
                        }
                    }
                    out.push(
                        u32::from_str_radix(&digits, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .ok_or_else(|| error("invalid Unicode scalar"))?,
                    );
                }
                _ => return Err(error("invalid escape sequence")),
            },
            _ => out.push(ch),
        }
    }
    Err(error("unterminated string literal"))
}

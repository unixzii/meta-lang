//! Tiny indentation-aware source writer. No external formatter is required.
use std::fmt::{Arguments, Write};

pub struct Writer {
    text: String,
    indent: usize,
    step: usize,
}

impl Writer {
    pub fn new(step: usize) -> Self {
        Self {
            text: String::new(),
            indent: 0,
            step,
        }
    }

    pub fn line(&mut self, text: impl AsRef<str>) {
        for line in text.as_ref().lines() {
            if !line.is_empty() {
                self.text
                    .extend(std::iter::repeat_n(' ', self.indent * self.step));
                self.text.push_str(line);
            }
            self.text.push('\n');
        }
    }

    /// Write directly for ordinary lines. Nested closure bodies already carry
    /// their relative indentation and need the current prefix on every line.
    pub fn line_fmt(&mut self, args: Arguments<'_>) {
        self.text
            .extend(std::iter::repeat_n(' ', self.indent * self.step));
        let start = self.text.len();
        self.text.write_fmt(args).unwrap();
        if self.indent != 0 && self.text[start..].contains('\n') {
            let prefix = " ".repeat(self.indent * self.step);
            let nested = self.text[start..].replace('\n', &format!("\n{prefix}"));
            self.text.truncate(start);
            self.text.push_str(&nested);
        }
        self.text.push('\n');
    }

    pub fn open_fmt(&mut self, header: Arguments<'_>) {
        self.line_fmt(format_args!("{header} {{"));
        self.indent += 1;
    }

    pub fn blank(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with("\n\n") {
            self.text.push('\n');
        }
    }

    pub fn open(&mut self, header: impl AsRef<str>) {
        self.open_fmt(format_args!("{}", header.as_ref()));
    }

    pub fn close(&mut self) {
        self.indent -= 1;
        self.line("}");
    }

    pub fn branch(&mut self, header: &str) {
        self.indent -= 1;
        self.open_fmt(format_args!("}} {header}"));
    }

    pub fn indent(&mut self) {
        self.indent += 1;
    }
    pub fn dedent(&mut self) {
        self.indent -= 1;
    }

    pub fn finish(mut self) -> String {
        debug_assert_eq!(self.indent, 0);
        self.text.truncate(self.text.trim_end().len());
        self.text.push('\n');
        self.text
    }
}

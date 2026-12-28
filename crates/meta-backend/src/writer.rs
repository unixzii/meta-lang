//! Tiny indentation-aware source writer. No external formatter is required.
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

    pub fn blank(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with("\n\n") {
            self.text.push('\n');
        }
    }

    pub fn open(&mut self, header: impl AsRef<str>) {
        self.line(format!("{} {{", header.as_ref()));
        self.indent += 1;
    }

    pub fn close(&mut self) {
        self.indent -= 1;
        self.line("}");
    }

    pub fn branch(&mut self, header: &str) {
        self.indent -= 1;
        self.open(format!("}} {header}"));
    }

    pub fn indent(&mut self) {
        self.indent += 1;
    }
    pub fn dedent(&mut self) {
        self.indent -= 1;
    }

    pub fn finish(self) -> String {
        debug_assert_eq!(self.indent, 0);
        format!("{}\n", self.text.trim_end())
    }
}

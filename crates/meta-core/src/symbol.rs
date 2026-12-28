use std::collections::HashMap;
use std::ops::Index;
use std::rc::Rc;

/// A spelling, not a declaration. Only meaningful in its originating session.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(u32);

#[derive(Debug, Default)]
pub struct Interner {
    index: HashMap<Rc<str>, Symbol>,
    strings: Vec<Rc<str>>,
}

impl Interner {
    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&symbol) = self.index.get(text) {
            return symbol;
        }
        let id = Symbol(
            self.strings
                .len()
                .try_into()
                .expect("symbol table exhausted"),
        );
        let text: Rc<str> = text.into();
        self.index.insert(text.clone(), id);
        self.strings.push(text);
        id
    }

    pub fn lookup(&self, text: &str) -> Option<Symbol> {
        self.index.get(text).copied()
    }
}

impl Index<Symbol> for Interner {
    type Output = str;

    fn index(&self, id: Symbol) -> &str {
        &self.strings[id.0 as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_survive_growth_and_are_local_to_a_session() {
        let mut symbols = Interner::default();
        let id = symbols.intern("same");
        for n in 0..1024 {
            symbols.intern(&n.to_string());
        }
        assert_eq!(id, symbols.intern("same"));
        assert_eq!(&symbols[id], "same");
        assert!(Interner::default().lookup("same").is_none());
    }
}

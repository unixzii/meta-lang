use std::collections::BTreeMap;
use std::fmt;

pub type Substitution = BTreeMap<String, Ty>;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ty {
    Unit,
    Bool,
    I32,
    F64,
    Text,
    Named(String, Vec<Ty>),
    Param(String),
    Optional(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
}

impl Ty {
    pub fn named(name: impl Into<String>) -> Self {
        Self::Named(name.into(), vec![])
    }

    pub fn optional(self) -> Self {
        if matches!(self, Self::Optional(_)) {
            self
        } else {
            Self::Optional(Box::new(self))
        }
    }

    pub fn required(&self) -> &Self {
        if let Self::Optional(inner) = self {
            inner
        } else {
            self
        }
    }

    pub fn numeric(&self) -> bool {
        matches!(self, Self::I32 | Self::F64)
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Unit => "Unit",
            Self::Bool => "Bool",
            Self::I32 => "Int32",
            Self::F64 => "Float64",
            Self::Text => "String",
            Self::Named(name, _) | Self::Param(name) => name,
            Self::Optional(_) => "Optional",
            Self::Result(..) => "Result",
        }
    }

    pub fn args(&self) -> Vec<&Ty> {
        match self {
            Self::Named(_, args) => args.iter().collect(),
            Self::Optional(inner) => vec![inner],
            Self::Result(key, value) => vec![key, value],
            _ => vec![],
        }
    }

    pub fn contains_param(&self, name: &str) -> bool {
        matches!(self, Self::Param(n) if n == name)
            || self.args().iter().any(|ty| ty.contains_param(name))
    }

    pub fn substitute(&self, subst: &Substitution) -> Ty {
        let sub = |ty: &Ty| Box::new(ty.substitute(subst));
        match self {
            Self::Param(name) => subst.get(name).cloned().unwrap_or_else(|| self.clone()),
            Self::Named(n, args) => Self::Named(
                n.clone(),
                args.iter().map(|a| a.substitute(subst)).collect(),
            ),
            Self::Optional(ty) => ty.substitute(subst).optional(),
            Self::Result(ok, err) => Self::Result(sub(ok), sub(err)),
            _ => self.clone(),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Self::Optional(inner) = self {
            return write!(f, "{inner}?");
        }
        f.write_str(self.name())?;
        let args = self.args();
        if !args.is_empty() {
            f.write_str("<")?;
            for (i, ty) in args.iter().enumerate() {
                if i != 0 {
                    f.write_str(", ")?;
                }
                write!(f, "{ty}")?;
            }
            f.write_str(">")?;
        }
        Ok(())
    }
}

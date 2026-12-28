use meta_ir::{Attribute, Function, Ident, Kind, Metadata, Module};
use meta_syntax::Result;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Type,
    Field,
    Method,
    Initializer,
    Function,
}

pub fn option<'a>(attr: &'a Attribute, name: &str) -> Option<&'a str> {
    attr.options
        .iter()
        .find(|(k, _)| k.text == name)
        .map(|(_, v)| v.text.as_str())
}

pub fn check_options(attr: &Attribute, options: &[&str]) -> Result<()> {
    for (key, _) in &attr.options {
        if !options.contains(&key.text.as_str()) {
            return Err(key
                .span
                .error(format!("unsupported @native option '{}'", key.text)));
        }
    }
    Ok(())
}

pub fn identifier(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|b| b == b'_' || b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn path(value: &str) -> bool {
    value.split('.').all(identifier)
}

pub fn native_name<'a>(meta: &'a Metadata, default: &'a str) -> &'a str {
    meta.native.as_ref().map_or(default, |a| &a.value.text)
}

pub fn original<'a>(module: &'a Module, f: &'a Function) -> &'a Function {
    if f.overrides {
        let base = module.types[f.id.owner.as_ref().unwrap()]
            .base
            .as_ref()
            .unwrap();
        module
            .implementation(&module.types[base], f, &Default::default())
            .expect("validated override")
    } else {
        f
    }
}

/// The backend owns the vocabulary and grammar of native annotations.
pub fn validate(
    module: &Module,
    check: impl Fn(&Ident, &Metadata, Site, usize) -> Result<()>,
) -> Result<()> {
    for data in module.types.values() {
        check(&data.name, &data.meta, Site::Type, 0)?;
        for field in &data.fields {
            check(&field.name, &field.meta, Site::Field, 0)?;
        }
        for case in &data.cases {
            check(&case.name, &data.meta, Site::Field, 0)?;
        }
    }
    for f in module.functions() {
        let site = if f.is_init() {
            Site::Initializer
        } else if f.id.owner.is_some() {
            Site::Method
        } else {
            Site::Function
        };
        check(&f.name, &f.meta, site, f.params.len())?;
    }
    Ok(())
}

/// Validate explicit lifetime policy and member paths after resolving
/// overrides. Two logical methods must not silently replace one another.
pub fn validate_classes(
    module: &Module,
    storage: &str,
    method_name: impl Fn(&Function) -> String,
) -> Result<()> {
    for data in module.types.values() {
        if let Some(attr) = &data.meta.native {
            if let Some(value) = option(attr, "storage") {
                let expected = if data.kind == Kind::Struct {
                    "value"
                } else {
                    storage
                };
                if value != expected {
                    return Err(attr
                        .name
                        .span
                        .error(format!("expected storage: {expected} on this target")));
                }
            }
            if option(attr, "construction").is_some_and(|value| value != "direct") {
                return Err(attr
                    .name
                    .span
                    .error("only construction: direct is supported"));
            }
        }
        let mut names = BTreeMap::new();
        for field in &data.fields {
            let key = native_name(&field.meta, &field.name.text);
            if names.insert(key.to_owned(), None).is_some() {
                return Err(field
                    .name
                    .span
                    .error(format!("duplicate native member '{key}'")));
            }
        }
        for method in data.methods.values().filter(|f| !f.is_init()) {
            let key = method_name(original(module, method));
            if let Some(previous) = names.insert(key.clone(), Some(&method.id.name))
                && previous != Some(&method.id.name)
            {
                return Err(method
                    .name
                    .span
                    .error(format!("duplicate native member '{key}'")));
            }
        }
    }
    Ok(())
}

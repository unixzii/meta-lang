use super::*;

pub fn validate_name(name: &Ident, meta: &Metadata, site: Site, arity: usize) -> Result<()> {
    if matches!(site, Site::Type | Site::Function)
        && !meta.external
        && matches!(
            name.text.as_str(),
            "Swift" | "Double" | "Void" | "Int" | "Optional" | "Any" | "Self"
        )
    {
        return Err(name
            .span
            .error("name conflicts with a Swift type or module"));
    }
    let Some(attr) = &meta.native else {
        return Ok(());
    };
    let value = &attr.value.text;
    match site {
        Site::Type => {
            check_options(attr, &["storage", "construction"])?;
            if !path(value) {
                return Err(attr.value.span.error("invalid Swift type path"));
            }
        }
        Site::Field => {
            check_options(attr, &["as"])?;
            if !path(value) || option(attr, "as").is_some_and(|ty| !path(ty)) {
                return Err(attr
                    .value
                    .span
                    .error("invalid Swift property or conversion type"));
            }
        }
        _ => {
            check_options(
                attr,
                if site == Site::Function {
                    &["module", "isolation"]
                } else {
                    &[]
                },
            )?;
            if option(attr, "isolation").is_some_and(|s| s != "caller") {
                return Err(attr.value.span.error("expected isolation: caller"));
            }
            if option(attr, "module").is_some_and(|m| !identifier(m)) {
                return Err(attr.value.span.error("invalid Swift module name"));
            }
            let symbol = if let Some((symbol, tail)) = value.split_once('(') {
                let Some(labels) = tail.strip_suffix(')') else {
                    return Err(attr.value.span.error("unclosed argument label list"));
                };
                if (!labels.is_empty() && !labels.ends_with(':'))
                    || labels.split_terminator(':').count() != arity
                    || !labels.split_terminator(':').all(identifier)
                {
                    return Err(attr
                        .value
                        .span
                        .error(format!("expected {arity} Swift argument label(s)")));
                }
                symbol
            } else {
                value
            };
            if !identifier(symbol) || (site == Site::Initializer && symbol != "init") {
                return Err(attr.value.span.error("invalid Swift callable name"));
            }
        }
    }
    Ok(())
}

pub fn ident(name: &str) -> String {
    escaped(name).into_owned()
}
pub fn escaped(name: &str) -> std::borrow::Cow<'_, str> {
    if matches!(
        name,
        "actor"
            | "associatedtype"
            | "any"
            | "as"
            | "async"
            | "await"
            | "catch"
            | "defer"
            | "deinit"
            | "do"
            | "extension"
            | "fallthrough"
            | "fileprivate"
            | "guard"
            | "inout"
            | "internal"
            | "is"
            | "nil"
            | "operator"
            | "precedencegroup"
            | "protocol"
            | "public"
            | "repeat"
            | "rethrows"
            | "self"
            | "Self"
            | "some"
            | "static"
            | "subscript"
            | "throw"
            | "throws"
            | "try"
            | "typealias"
            | "where"
            | "Any"
            | "Type"
    ) {
        format!("\x60{name}\x60").into()
    } else {
        name.into()
    }
}

pub fn quote(text: &str) -> String {
    quoted(text, |ch| format!("\\u{{{:x}}}", ch as u32))
}

pub fn generics(names: &[String]) -> String {
    generic_list(&names.iter().map(|n| ident(n)).collect::<Vec<_>>())
}

pub fn labeled(label: &str, value: String) -> String {
    if label == "_" {
        value
    } else {
        format!("{}: {value}", ident(label))
    }
}

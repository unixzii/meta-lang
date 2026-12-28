use std::collections::BTreeSet;

use meta_ir::{Interner, Kind, Module, Ty};
use meta_syntax::{Result, ast};

pub fn builtin(name: &str) -> bool {
    matches!(
        name,
        "Unit"
            | "Bool"
            | "Int32"
            | "Float64"
            | "String"
            | "Result"
            | "min"
            | "max"
            | "sameIdentity"
            | "ok"
            | "err"
    )
}

pub fn check_name(name: &ast::Ident, symbols: &Interner) -> Result<()> {
    check_spelling(&symbols[name.symbol], name.span)
}

pub fn check_spelling(text: &str, span: meta_syntax::Span) -> Result<()> {
    if text.starts_with("__meta") || text.starts_with("MetaRuntime") || text == "_" {
        return Err(span.error("this name is reserved by the compiler"));
    }
    Ok(())
}

pub fn generic_params(params: &[ast::TypeParameter], module: &Module) -> Result<Vec<String>> {
    let mut names = BTreeSet::new();
    for parameter in params {
        let param = &parameter.name;
        check_name(param, &module.symbols)?;
        let text = &module.symbols[param.symbol];
        if builtin(text) || module.types.contains_key(text) || !names.insert(text) {
            return Err(param
                .span
                .error(format!("invalid or duplicate type parameter '{}'", text)));
        }
    }
    Ok(params
        .iter()
        .map(|p| module.symbols[p.name.symbol].to_owned())
        .collect())
}

pub fn resolve(module: &Module, params: &[String], syntax: &ast::Type) -> Result<Ty> {
    let name = &module.symbols[syntax.name.symbol];
    let span = syntax.name.span;
    let args: Vec<_> = syntax
        .args
        .iter()
        .map(|arg| value_type(module, params, arg))
        .collect::<Result<_>>()?;
    let arity = match name {
        "Unit" | "Bool" | "Int32" | "Float64" | "String" => 0,
        "Result" => 2,
        _ if params.iter().any(|p| p == name) => 0,
        _ => module
            .types
            .get(name)
            .ok_or_else(|| span.error(format!("unknown type '{name}'")))?
            .generics
            .len(),
    };
    if args.len() != arity {
        return Err(span.error(format!(
            "'{name}' expects {arity} type argument(s), found {}",
            args.len()
        )));
    }
    let ty = match name {
        "Unit" => Ty::Unit,
        "Bool" => Ty::Bool,
        "Int32" => Ty::I32,
        "Float64" => Ty::F64,
        "String" => Ty::Text,
        "Result" => {
            if !matches!(&args[1], Ty::Named(n, _) if module.types[n].kind == Kind::Enum) {
                return Err(span.error("the error type of Result must be an enum"));
            }
            Ty::Result(Box::new(args[0].clone()), Box::new(args[1].clone()))
        }
        _ if params.iter().any(|p| p == name) => Ty::Param(name.to_owned()),
        _ => Ty::Named(name.to_owned(), args),
    };
    if syntax.optional && ty == Ty::Unit {
        return Err(span.error("Unit cannot be nullable"));
    }
    Ok(if syntax.optional { ty.optional() } else { ty })
}

pub fn value_type(module: &Module, params: &[String], syntax: &ast::Type) -> Result<Ty> {
    let ty = resolve(module, params, syntax)?;
    if ty == Ty::Unit {
        return Err(syntax.name.span.error("expected a value type, found Unit"));
    }
    Ok(ty)
}

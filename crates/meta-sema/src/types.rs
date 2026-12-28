use std::collections::BTreeSet;

use meta_ir::{Ident, Kind, Module, Ty};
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

pub fn check_name(name: &Ident) -> Result<()> {
    if name.text.starts_with("__meta") || name.text.starts_with("MetaRuntime") || name.text == "_" {
        return Err(name.span.error("this name is reserved by the compiler"));
    }
    Ok(())
}

pub fn generic_params(params: &[ast::TypeParameter], module: &Module) -> Result<Vec<String>> {
    let mut names = BTreeSet::new();
    for parameter in params {
        let param = &parameter.name;
        check_name(param)?;
        if builtin(&param.text)
            || module.types.contains_key(&param.text)
            || !names.insert(&param.text)
        {
            return Err(param.span.error(format!(
                "invalid or duplicate type parameter '{}'",
                param.text
            )));
        }
    }
    Ok(params.iter().map(|p| p.name.text.clone()).collect())
}

pub fn resolve(module: &Module, params: &[String], syntax: &ast::Type) -> Result<Ty> {
    let name = &syntax.name.text;
    let span = syntax.name.span;
    let args: Vec<_> = syntax
        .args
        .iter()
        .map(|arg| value_type(module, params, arg))
        .collect::<Result<_>>()?;
    let arity = match name.as_str() {
        "Unit" | "Bool" | "Int32" | "Float64" | "String" => 0,
        "Result" => 2,
        _ if params.contains(name) => 0,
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
    let ty = match name.as_str() {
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
        _ if params.contains(name) => Ty::Param(name.clone()),
        _ => Ty::Named(name.clone(), args),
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

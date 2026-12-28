use std::collections::BTreeSet;

use meta_ir::*;
use meta_syntax::{Result, ast};

pub fn builtin(name: &str) -> bool {
    matches!(
        name,
        "Unit"
            | "Bool"
            | "Int32"
            | "UInt8"
            | "Float32"
            | "Float64"
            | "String"
            | "min"
            | "max"
            | "sameIdentity"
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

pub fn generic_params(
    params: &[ast::TypeParameter],
    module: &Module,
    enum_owner: Option<&str>,
) -> Result<Vec<String>> {
    let mut names = BTreeSet::new();
    for parameter in params {
        let param = &parameter.name;
        check_name(param, &module.symbols)?;
        let text = &module.symbols[param.symbol];
        // Enum parameters are lexical inside payload declarations. A consumer
        // declaring a type named T or E must not invalidate imported enums.
        let conflicts =
            enum_owner.map_or_else(|| module.types.contains_key(text), |owner| owner == text);
        if builtin(text) || conflicts || !names.insert(text) {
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

pub fn resolve(module: &Module, params: &[Ty], syntax: &ast::Type) -> Result<Ty> {
    let name = &module.symbols[syntax.name.symbol];
    let span = syntax.name.span;
    if name == ast::FUNCTION_TYPE {
        let (result, inputs) = syntax.args.split_last().unwrap();
        let inputs = inputs
            .iter()
            .map(|t| value_type(module, params, t))
            .collect::<Result<Vec<_>>>()?;
        let ty = module
            .tcx
            .function(&inputs, resolve(module, params, result)?, syntax.is_async);
        return Ok(if syntax.optional {
            module.tcx.optional(ty)
        } else {
            ty
        });
    }
    let args: Vec<_> = syntax
        .args
        .iter()
        .map(|arg| resolve(module, params, arg))
        .collect::<Result<_>>()?;
    let param = params.iter().find(|&&p| module.name(p) == name);
    let arity = match name {
        "Unit" | "Bool" | "Int32" | "UInt8" | "Float32" | "Float64" | "String" => 0,
        _ if param.is_some() => 0,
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
        "Unit" => Ty::UNIT,
        "Bool" => Ty::BOOL,
        "Int32" => Ty::I32,
        "UInt8" => Ty::U8,
        "Float32" => Ty::F32,
        "Float64" => Ty::F64,
        "String" => Ty::TEXT,
        _ => param
            .copied()
            .unwrap_or_else(|| module.tcx.named(DefId(syntax.name.symbol), args)),
    };
    if syntax.optional && ty == Ty::UNIT {
        return Err(span.error("Unit cannot be nullable"));
    }
    Ok(if syntax.optional {
        module.tcx.optional(ty)
    } else {
        ty
    })
}

pub fn value_type(module: &Module, params: &[Ty], syntax: &ast::Type) -> Result<Ty> {
    let ty = resolve(module, params, syntax)?;
    if ty == Ty::UNIT {
        return Err(syntax.name.span.error("expected a value type, found Unit"));
    }
    Ok(ty)
}

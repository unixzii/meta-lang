//! Resolve signatures before bodies, allowing forward references across files.
mod calls;
mod check;
mod declarations;
mod interfaces;
mod types;

use meta_ir::{Kind, Module, Ty};
use meta_syntax::{Result, ast};

pub fn analyze(syntax: ast::Module, target: &str) -> Result<Module> {
    let ast::Module { items, symbols, .. } = syntax;
    let mut module = declarations::collect(&items, symbols, target)?;
    declarations::validate(&module)?;
    check::bodies(&mut module, items)?;
    Ok(module)
}

fn reference(ty: &Ty, module: &Module) -> bool {
    match ty {
        Ty::Named(n, _) => matches!(module.types[n].kind, Kind::Class | Kind::Interface),
        _ => false,
    }
}

fn assignable(from: &Ty, to: &Ty, module: &Module) -> bool {
    if from == to {
        return true;
    }
    if let Ty::Optional(ty) = to {
        return assignable(from.required(), ty, module);
    }
    match (from, to) {
        (Ty::Named(name, _), Ty::Named(base, _)) => {
            module.types[name].base.as_ref() == Some(base) || module.interfaces(from).contains(to)
        }
        _ => false,
    }
}

//! Resolve signatures before bodies, allowing forward references across files.
mod calls;
mod capabilities;
mod check;
mod declarations;
mod interfaces;
mod operators;
mod types;

use meta_ir::{Kind, Module, Ty, TyKind};
use meta_syntax::{Result, ast};

pub fn analyze(syntax: ast::Module, target: &str) -> Result<Module> {
    let ast::Module { items, symbols, .. } = syntax;
    let mut module = declarations::collect(&items, symbols, target)?;
    declarations::validate(&module)?;
    operators::register(&mut module)?;
    check::bodies(&mut module, items)?;
    Ok(module)
}

fn reference(ty: &Ty, module: &Module) -> bool {
    match module.kind(*ty) {
        TyKind::Named(n, _) => module.types[n].kind == Kind::Class,
        _ => false,
    }
}

fn satisfies(module: &Module, actual: Ty, expected: Ty) -> bool {
    let view = module.bound(actual);
    view == expected || module.interfaces(&actual).contains(&expected)
}

fn assignable(from: &Ty, to: &Ty, module: &Module) -> bool {
    if from == to {
        return true;
    }
    if let TyKind::Optional(ty) = module.kind(*to) {
        return assignable(&module.tcx.required(*from), &ty, module);
    }
    match (module.kind(*from), module.kind(*to)) {
        (TyKind::Named(name, _), TyKind::Named(base, _)) => {
            module.types[name].base.as_deref() == Some(base)
        }
        _ => false,
    }
}

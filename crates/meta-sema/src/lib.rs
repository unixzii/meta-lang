//! Resolve signatures before bodies, allowing forward references across files.
mod bounds;
mod calls;
mod check;
mod declarations;
mod interfaces;
mod operators;
mod types;

use meta_ir::{Kind, Module, Ty, TyKind};
use meta_syntax::{Result, ast};

pub const CORE: &str = include_str!("../../../stdlib/Core.meta");

pub fn analyze(mut syntax: ast::Module, target: &str) -> Result<Module> {
    // Library clients of the checker can supply a single parsed source.
    if !syntax.items.iter().any(|i| {
        i.modifiers.trusted
            && i.modifiers
                .attributes
                .iter()
                .any(|a| a.name.text == "intrinsic" && a.value.text == "i32")
    }) {
        meta_syntax::parse_library(&mut syntax, 0, CORE, target)?;
    }
    isolate_library_names(&mut syntax);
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
    actual == expected || module.interfaces(&actual).contains(&expected)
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

// Keep the embedded library's private view of a shadowed declaration. Source
// references in a user file still resolve to that file's own declaration.
fn isolate_library_names(syntax: &mut ast::Module) {
    use std::collections::{BTreeMap, BTreeSet};
    let user: BTreeSet<_> = syntax
        .items
        .iter()
        .filter(|i| !i.modifiers.trusted)
        .map(|i| i.name.symbol)
        .collect();
    let mut renames = BTreeMap::new();
    for decl in &mut syntax.items {
        let item = &mut decl.item;
        if item.modifiers.trusted
            && user.contains(&item.name.symbol)
            && matches!(&item.kind, ast::ItemKind::Nominal(n) if n.kind == ast::Kind::Interface)
        {
            let mut name = format!("_Core_{}", &syntax.symbols[item.name.symbol]);
            while syntax.symbols.lookup(&name).is_some() {
                name.push('_');
            }
            let new = syntax.symbols.intern(&name);
            renames.insert(item.name.symbol, new);
            item.name.symbol = new;
        }
    }
    if renames.is_empty() {
        return;
    }
    let rename = |ty: &mut ast::Type| {
        if let Some(name) = renames.get(&ty.name.symbol) {
            ty.name.symbol = *name;
        }
    };
    for decl in syntax.items.iter_mut().filter(|i| i.modifiers.trusted) {
        let item = &mut decl.item;
        for p in &mut item.generics {
            p.bounds.iter_mut().for_each(rename);
        }
        if let ast::ItemKind::Nominal(n) = &mut item.kind {
            n.bases.iter_mut().for_each(rename);
            for assoc in &mut n.associated {
                assoc.bounds.iter_mut().for_each(rename);
            }
            for method in &mut n.methods {
                for p in &mut method.generics {
                    p.bounds.iter_mut().for_each(rename);
                }
            }
        }
    }
}

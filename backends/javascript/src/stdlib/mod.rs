//! Native library bodies and their optional TypeScript declarations.
use std::collections::BTreeSet;

// Keep the order explicit. A library can use types emitted from Meta source.
pub(super) fn emit(libraries: &BTreeSet<String>, code: &mut String, types: &mut String) {
    for (name, source, declarations) in [
        (
            "Concurrency",
            include_str!("Concurrency.mjs"),
            Some(include_str!("Concurrency.d.ts")),
        ),
        (
            "JSON",
            include_str!("JSON.mjs"),
            Some(include_str!("JSON.d.ts")),
        ),
        ("SIMD", include_str!("SIMD.mjs"), None),
    ] {
        if libraries.contains(name) {
            code.push('\n');
            code.push_str(source);
            if let Some(declarations) = declarations {
                types.push('\n');
                types.push_str(declarations);
            }
        }
    }
}

#[test]
fn native_code_alone_can_require_runtime_helpers() {
    use meta_backend::{Backend, CodegenContext};
    use meta_ir::Module;

    // Omit the Meta declarations so no generated string boundary can pull
    // in the text validator on behalf of the native implementation.
    let outputs = super::JavaScript
        .generate(&CodegenContext {
            module: &Module::default(),
            name: "Native",
            libraries: &BTreeSet::from(["JSON".into()]),
        })
        .unwrap();
    let js = &outputs
        .iter()
        .find(|o| o.name == "Native.mjs")
        .unwrap()
        .contents;
    assert_eq!(js.matches("function __metaText(").count(), 1);
    assert!(!js.contains("function __metaIndex("));
}

use meta_ir::{Intrinsic, Module, Stmt, Ty};
use meta_syntax::{Result, ast};

const COLLECTIONS: &str = include_str!("../../../stdlib/Collections.meta");

fn library(core: &str, collections: &str) -> Result<Module> {
    let mut syntax = ast::Module::default();
    meta_syntax::parse_library(&mut syntax, 0, core, "test")?;
    meta_syntax::parse_library(&mut syntax, 1, collections, "test")?;
    meta_sema::analyze(syntax, "test")
}

#[test]
fn compact_and_nominal_types_share_declaration_and_conformance_queries() {
    let m = library(meta_sema::CORE, COLLECTIONS).unwrap();
    assert_eq!(m.literal_defaults["integer"], Ty::I32);
    assert_eq!(m.literal_defaults["decimal"], Ty::F64);
    let i32 = m.nominal(Ty::I32).unwrap();
    assert_eq!(i32.name.text, "Int32");
    assert_eq!(i32.methods["adding"].meta.intrinsic, Some(Intrinsic::Add));
    assert_eq!(
        m.nominal(m.types["List"].ty).unwrap().meta.intrinsic,
        Some(Intrinsic::List)
    );
    let views = m.interfaces(&Ty::I32);
    for bound in ["Integer", "Numeric", "Equatable", "SignedInteger", "MapKey"] {
        assert_eq!(views.iter().filter(|&&v| v == m.types[bound].ty).count(), 1);
    }
    let append = &m.types["MutableList"].methods["add"];
    assert!(append.meta.intrinsic.unwrap().writes());
    assert!(!append.has_fallback());
    assert!(Intrinsic::Divide.may_fail(Ty::I32));
    assert!(!Intrinsic::Divide.may_fail(Ty::F64));
    let count = &m.nominal(Ty::TEXT).unwrap().methods["scalarCount"];
    assert!(count.has_fallback());
    assert!(count.body.iter().any(|s| matches!(s, Stmt::ForEach { .. })));
}

#[test]
fn invalid_storage_or_literal_declarations_never_reach_body_checking() {
    for (extra, reason) in [
        (
            r#"@intrinsic("i32") data class Extra {}"#,
            "duplicate type intrinsic",
        ),
        (
            r#"@intrinsic("i32") class Extra {}"#,
            "expects a Data declaration",
        ),
        (
            r#"@intrinsic("map") data class Extra<T> {}"#,
            "2 type parameter",
        ),
        (
            r#"@intrinsic("list") data class Extra<T> { let x: T }"#,
            "stored fields",
        ),
        (
            r#"@intrinsic("list.append") class Extra {}"#,
            "type or interface intrinsic",
        ),
        (
            r#"@intrinsic("unknown") class Extra {}"#,
            "unknown intrinsic",
        ),
        (
            r#"@native("Host") @intrinsic("list") data class Extra<T> {}"#,
            "conflicting",
        ),
        (
            r#"@literal("integer") data class Extra {}"#,
            "unsupported literal",
        ),
    ] {
        let err = library(meta_sema::CORE, extra).unwrap_err();
        assert!(err.message.contains(reason), "{extra}: {err}");
        assert_eq!(err.span.file, 1);
    }
    for (before, after, reason) in [
        (
            r#"@literal("decimal")"#,
            r#"@literal("decimal", inferred: yes)"#,
            "duplicate inferred",
        ),
        (
            r#"@literal("integer", inferred: yes)"#,
            r#"@literal("integer")"#,
            "missing inferred",
        ),
        (
            r#"@literal("integer")"#,
            r#"@literal("integer", wrong: yes)"#,
            "expected @literal",
        ),
        (
            r#"@literal("integer")"#,
            r#"@literal("integer") @literal("integer")"#,
            "duplicate literal",
        ),
        (
            "func hasNext() -> Bool",
            "func hasNext() -> Int32",
            "invalid intrinsic interface",
        ),
        (
            "type Cursor: Iterator<T>",
            "type Cursor",
            "invalid intrinsic interface",
        ),
        (
            "func iterator() -> Cursor",
            "func iterator() -> T",
            "invalid intrinsic interface",
        ),
        (
            "let scalarCount: Int32 {",
            "let scalarCount: Bool {",
            "string.scalarCount",
        ),
        ("return count", "return false", "expected Int32"),
    ] {
        let core = meta_sema::CORE.replacen(before, after, 1);
        assert_ne!(core, meta_sema::CORE);
        let err = library(&core, "").unwrap_err();
        assert!(err.message.contains(reason), "{after}: {err}");
    }
}

#[test]
fn collection_signatures_check_receiver_arguments_result_and_effects() {
    for (source, reason) in [
        (
            r#"@intrinsic("list") data class A<T> {
               @intrinsic("list.append") func add(x: T)
           }"#,
            "list.append",
        ),
        (
            r#"@intrinsic("mutableList") class A<T> {
               @intrinsic("list.append") func add(x: T) -> Bool
           }"#,
            "list.append",
        ),
        (
            r#"@intrinsic("mutableList") class A<T> {
               @intrinsic("list.append") async func add(x: T)
           }"#,
            "list.append",
        ),
        (
            r#"@intrinsic("mutableList") class A<T> {
               @intrinsic("list.append") func add(x: Bool)
           }"#,
            "list.append",
        ),
        (
            r#"@intrinsic("list") data class A<T> {
               @intrinsic("list.get") let get: T
           }"#,
            "list.get",
        ),
        (
            r#"@intrinsic("list") data class A<T> {
               @intrinsic("list.size") let size: Int32
               @intrinsic("list.size") let count: Int32
           }"#,
            "duplicate intrinsic operation",
        ),
        (
            r#"@intrinsic("list") data class A<T> {}
           @intrinsic("list.new") func f<T>(x: T) -> A<T>"#,
            "list.new",
        ),
    ] {
        let error = library(meta_sema::CORE, source).unwrap_err();
        assert!(error.message.contains(reason), "{source}: {error}");
        assert_eq!(error.span.file, 1);
        assert!(source[error.span.start as usize..].starts_with("intrinsic"));
    }
}

#[test]
fn relational_operators_have_independent_declaration_identities() {
    use meta_ir::Operator;
    let m = library(meta_sema::CORE, "").unwrap();
    for name in [
        "Int32",
        "UInt64",
        "Float32",
        "Float64",
        "String",
        "StringIndex",
        "UnicodeScalar",
    ] {
        let ty = &m.types[name];
        for (operator, op) in [
            (Operator::Less, Intrinsic::LessThan),
            (Operator::LessEqual, Intrinsic::LessEqual),
            (Operator::Greater, Intrinsic::GreaterThan),
            (Operator::GreaterEqual, Intrinsic::GreaterEqual),
        ] {
            let bindings = &ty.operators[&operator];
            assert_eq!(bindings.len(), 1, "{name}");
            let witness = m.function(&bindings[0].method);
            assert_eq!(witness.meta.intrinsic, Some(op));
            assert_eq!(witness.params[0].ty, ty.ty);
            assert_eq!(witness.result, Ty::BOOL);
        }
    }
    assert!(
        !m.types["Comparable"]
            .operators
            .contains_key(&Operator::GreaterEqual)
    );
    assert!(!m.types["Bool"].operators.contains_key(&Operator::Less));
}

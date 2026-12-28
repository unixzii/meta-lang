use meta_ir::{Module, Operator};
use meta_syntax::Result;

fn check(source: &str) -> Result<Module> {
    meta_sema::analyze(meta_syntax::parse(0, source, "test")?, "test")
}

fn rejects(source: &str, message: &str) {
    let error = check(source).unwrap_err();
    assert!(error.message.contains(message), "{source}: {error}");
}

#[test]
fn registers_ordinary_methods_with_distinct_operator_roles() {
    let module = check(
        r#"
        @native("Host") external class Number {
            @operator("-") @native("inverse") func negate() -> Number
            @native("difference") @operator("-") func subtract(other: Number) -> Number
            @operator("[]") func field(key: String) -> Int32
            @operator("[]") func element(index: Int32) -> String
            @operator("[]=") func set(key: String, value: String)
        }
    "#,
    )
    .unwrap();
    let data = &module.types["Number"];
    assert_eq!(data.operators[&Operator::IndexGet].len(), 2);
    assert_eq!(data.operators[&Operator::Negate][0].method.name, "negate");
    assert_eq!(
        data.operators[&Operator::Subtract][0].method.name,
        "subtract"
    );
    assert_eq!(
        data.methods["negate"]
            .meta
            .native
            .as_ref()
            .unwrap()
            .value
            .text,
        "inverse"
    );
}

#[test]
fn validates_annotation_sites_and_signatures() {
    for declaration in [
        r#"@operator("[]") func f(i: Int32) -> Int32 { return i }"#,
        r#"@operator("[]") class C {}"#,
        r#"class C { @operator("[]") let x: Int32 = 0 }"#,
        r#"class C { @operator("[]") init() {} }"#,
    ] {
        rejects(declaration, "requires an instance method");
    }
    for (method, message) in [
        (
            r#"@operator("+") @operator("-") func f(x: Int32) -> Int32"#,
            "duplicate @operator",
        ),
        (
            r#"@operator("[]", unused: yes) func f(x: String) -> String"#,
            "accepts only",
        ),
        (
            r#"@operator("[]") async func f(x: String) -> String"#,
            "must be synchronous",
        ),
        (
            r#"@operator("==") func f(x: Int32) -> Bool"#,
            "unsupported operator",
        ),
        (r#"@operator("+") func f() -> Int32"#, "explicit parameter"),
        (r#"@operator("[]") func f(x: Int32)"#, "must return a value"),
        (
            r#"@operator("[]=") func f(i: Int32, x: Int32) -> Bool"#,
            "must return Unit",
        ),
        (r#"@operator("*") func f(x: Int32)"#, "must return a value"),
        (
            r#"@operator("[]") func f(x: Int32) -> Int32 @operator("[]") func g(y: Int32) -> String"#,
            "duplicate operator",
        ),
    ] {
        rejects(&format!("interface A {{ {method} }}"), message);
    }
}

#[test]
fn inherited_operators_keep_specialized_declarations_and_witnesses() {
    let module = check(
        r#"
        interface Reader<K, V> { @operator("[]") func read(key: K) -> V }
        interface Child<T>: Reader<String, T> {}
        class Document: Child<Int32> {
            func read(key: String) -> Int32 { return 0 }
        }
        @native("Base") external open class Base {
            init()
            @operator("[]") open func at(index: Int32) -> Bool
        }
        class Derived: Base {
            init(): super() {}
            override func at(index: Int32) -> Bool { return true }
        }
    "#,
    )
    .unwrap();
    for (name, receiver) in [
        ("Child", "Reader<String, T>"),
        ("Document", "Document"),
        ("Derived", "Derived"),
    ] {
        let entries = &module.types[name].operators[&Operator::IndexGet];
        assert_eq!(entries.len(), 1);
        assert_eq!(module.describe(entries[0].receiver), receiver);
        assert_eq!(
            entries[0].method.owner.as_deref(),
            Some(module.name(entries[0].receiver))
        );
    }
}

#[test]
fn rejects_inherited_conflicts_after_substitution() {
    rejects(
        r#"
        interface Keyed<K> { @operator("[]") func read(key: K) -> String }
        interface Numbered { @operator("[]") func at(index: Int32) -> Bool }
        interface Both: Keyed<Int32>, Numbered {}
    "#,
        "duplicate operator",
    );
    rejects(
        r#"
        interface A { @operator("+") func apply(x: Int32) -> Int32 }
        class B: A { @operator("-") func apply(x: Int32) -> Int32 { return x } }
    "#,
        "conflicting operator bindings",
    );
}

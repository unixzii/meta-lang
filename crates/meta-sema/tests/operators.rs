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

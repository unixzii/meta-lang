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
        @native("Host") class Number {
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
            r#"@operator("**") func f(x: Int32) -> Bool"#,
            "unsupported operator",
        ),
        (r#"@operator("+") func f() -> Int32"#, "explicit parameter"),
        (
            r#"@operator("==") func f(x: Self) -> Int32"#,
            "must return Bool",
        ),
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
        @native("Base") open class Base {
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

#[test]
fn arithmetic_uses_the_left_operand_and_resolves_declared_overloads() {
    let source = r#"
        data class Vector {
            let x: Int32
            @operator("+") func plus(rhs: Vector) -> Vector { return Vector(this.x + rhs.x) }
            @operator("-") func minus(rhs: Vector) -> Vector { return Vector(this.x - rhs.x) }
            @operator("-") func negated() -> Vector { return Vector(-this.x) }
            @operator("*") func scale(n: Int32) -> Vector { return Vector(this.x * n) }
            @operator("*") func product(rhs: Vector) -> Int32 { return this.x * rhs.x }
            @operator("/") func divide(n: Int32) -> Vector { return Vector(this.x / n) }
            @operator("%") func remainder(n: Int32) -> Vector { return Vector(this.x % n) }
        }
    "#;
    check(&format!(
        "{source} func f(a: Vector, b: Vector) -> Int32 {{
        let v = -a + b * 2 - a / 3 % 2
        return v * a
    }}"
    ))
    .unwrap();
    rejects(
        &format!("{source} func f(v: Vector) {{ let x = 2 * v }}"),
        "invalid operands",
    );
    rejects(
        &format!("{source} func f(v: Vector) {{ let x = v * true }}"),
        "no matching operator",
    );
    rejects(
        &format!("{source} func f(v: Vector) {{ var x = v x += v }}"),
        "invalid operands",
    );
}

#[test]
fn conversion_ranking_uses_static_types_and_diagnoses_ties() {
    let source = r#"
        @native("View") open class View { init() }
        class Button: View { init(): super() {} }
        interface Ops {
            @operator("+") func optional(v: Button?) -> Int32
            @operator("+") func view(v: View) -> Bool
            @operator("-") func object(v: View) -> Bool
            @operator("-") func button(v: Button) -> String
            @operator("*") func multiply(v: Float64) -> String
            @operator("*") func scale(v: Int32) -> Bool
            @operator("/") func viaView(v: View?) -> Bool
            @operator("/") func viaOther(v: Button?) -> Bool
            @operator("%") func number(v: Int32?) -> Bool
            @operator("%") func text(v: String?) -> Bool
        }
    "#;
    check(&format!(
        "{source} func f<O: Ops>(o: O, b: Button, v: View) {{
        let a: Bool = o + b
        let c: String = o - b
        let d: Bool = o - v
        let e: Bool = o * -2
        let g: String = o * 2.0
        let large: String = o * 2147483648
        let minimum: Bool = o * -2147483648
        let h: Int32 = o + null
    }}"
    ))
    .unwrap();
    for expr in ["o / null", "o % null"] {
        rejects(
            &format!("{source} func f<O: Ops>(o: O) -> Bool {{ return {expr} }}"),
            "ambiguous operator",
        );
    }
}

#[test]
fn specialization_can_make_distinct_declarations_ambiguous() {
    let source = r#"
        interface Sink<T> {
            @operator("+") func typed(v: T) -> Bool
            @operator("+") func text(v: String) -> String
        }
    "#;
    check(&format!(
        "{source} func f<S: Sink<Int32>>(s: S) -> String {{ return s + \"x\" }}"
    ))
    .unwrap();
    rejects(
        &format!("{source} func f<S: Sink<String>>(s: S) -> String {{ return s + \"x\" }}"),
        "ambiguous operator",
    );
}

#[test]
fn subscripts_require_a_binding_even_if_get_and_set_exist() {
    let source = "interface Store { func get(i: Int32) -> Bool func set(i: Int32, v: Bool) }";
    check(&format!(
        "{source} func f<S: Store>(s: S) {{ s.set(0, s.get(1)) }}"
    ))
    .unwrap();
    rejects(
        &format!("{source} func f<S: Store>(s: S) {{ let v = s[0] }}"),
        "no operator '[]'",
    );
    rejects(
        &format!("{source} func f<S: Store>(s: S) {{ s[0] = true }}"),
        "no operator '[]='",
    );
}

#[test]
fn setters_consider_both_operands_without_preferring_the_first() {
    let source = r#"
        interface Store {
            @operator("[]=") func number(key: String, n: Int32)
            @operator("[]=") func text(key: String, value: String)
            @operator("[]=") func indexed(i: Int32, value: String)
            @operator("[]=") func optionalKey(k: Int32?, b: Bool)
            @operator("[]=") func optionalValue(k: Int32, b: Bool?)
        }
    "#;
    check(&format!(
        r#"{source} func f<S: Store>(s: S) {{
        s["count"] = 3
        s["name"] = "test"
        s[0] = "item"
        s[null] = true
        s[0] = null
    }}"#
    ))
    .unwrap();
    rejects(
        &format!("{source} func f<S: Store>(s: S) {{ s[0] = true }}"),
        "ambiguous operator '[]='",
    );
    rejects(
        &format!("{source} func f<S: Store>(s: S) {{ s[0] = 1 }}"),
        "no matching operator",
    );
    rejects(
        &format!("{source} func f<S: Store>(s: S) {{ let x = s[0] }}"),
        "no operator '[]'",
    );
}

#[test]
fn resolves_contextual_arguments_and_respects_member_visibility() {
    let source = r#"
        enum Flag { case yes, no }
        class Doc {
            @operator("[]") private func read(key: String) -> Bool { return true }
            @operator("[]=") func setFlag(key: String, flag: Flag) {}
            @operator("[]=") func setHandler(key: String, op: (Bool) -> Bool) {}
            @operator("[]=") func setResult(key: String, value: Flag?) {}
            func demo() {
                this["flag"] = .yes
                this["handler"] = { x in !x }
                this["flag"] = null
                this["flag"] = switch this["flag"] { case true: .no case false: .yes }
            }
        }
    "#;
    check(source).unwrap();
    rejects(
        &format!(r#"{source} func f(d: Doc) {{ let ok = d["flag"] }}"#),
        "not accessible",
    );
    rejects(
        &format!(r#"{source} func f(d: Doc) {{ d["n"] += 1 }}"#),
        "not accessible",
    );
}

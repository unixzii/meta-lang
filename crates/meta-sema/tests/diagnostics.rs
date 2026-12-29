use meta_syntax::parse;

fn rejects(source: &str, message: &str) {
    let module = parse(0, source, "js").unwrap();
    let err = meta_sema::analyze(module, "js").unwrap_err();
    assert!(err.message.contains(message), "{source}: {err}");
}

#[test]
fn checks_exported_surfaces() {
    rejects(
        "data class Hidden {} export func leak() -> Hidden { return Hidden() }",
        "non-exported type",
    );
    rejects("export data class S { var x: Int32 }", "let fields");
    rejects(
        "export data class S { private let x: Int32 }",
        "explicit data class initializer",
    );
    rejects("func f(x: Missing) {}", "unknown type");
    rejects("func f() {} func f() {}", "duplicate");
    rejects(
        "data class A { let b: B } data class B { let a: A? }",
        "recursive data class",
    );
}

#[test]
fn checks_control_flow() {
    rejects(
        "func f() -> Int32 { if true { return 1 } }",
        "not all paths",
    );
    rejects("func f() { break }", "loop control");
    rejects("func f() { return 1 }", "return type");
    rejects("func f() { if 1 { return } }", "expected Bool");
    rejects("func f() { return; f() }", "unreachable");
    rejects(
        "enum A { case a, b } func f(x: A) { switch x { case .a: } }",
        "missing .b",
    );
}

#[test]
fn checks_values_and_assignments() {
    rejects("func f() { let x = 42; x += 1 }", "immutable");
    rejects("func f(x: String) -> Int32 { return x }", "expected Int32");
    rejects("func f() -> Int32 { return 2147483648 }", "outside Int32");
    rejects("func f() { let a = null }", "nullable");
    rejects(
        "func f(x: Bool) {} func g() { f(y: true) }",
        "argument label",
    );
    rejects("func f() -> Int32 { return 1.5 + 1 }", "expected Int32");
}

#[test]
fn checks_bindings_and_inheritance() {
    rejects("func missing()", "bodyless function");
    rejects(
        "@native(\"A\") @native(\"B\") class Base",
        "duplicate @native",
    );
    rejects("@native(\"B\") class Base {} class C: Base {}", "open base");
    rejects("class C { override func f() {} }", "no inherited method");
    rejects("class C { let x: Int32 }", "needs an initializer");
    rejects(
        "class C { init() { this.f() } func f() {} }",
        "during initialization",
    );
    let base = "@native(\"B\") open class Base { init() open func f() -> Int32 }";
    rejects(
        &format!(
            "{base} class C: Base {{ init(): super() {{}} func f() -> Int32 {{ return 1 }} }}"
        ),
        "explicit override",
    );
    rejects(
        &format!("{base} class C: Base {{ init(): super() {{}} override func f() {{}} }}"),
        "does not match",
    );
}

#[test]
fn checks_generic_arity_and_invariance() {
    rejects(
        "data class Pair<A, B> {} func f(x: Pair<Bool>) {}",
        "2 type argument",
    );
    rejects("func empty<T>() {}", "unused function type");
    rejects(
        "data class Box<T> { let item: T } func f(b: Box<Int32>) -> Box<Bool> { return b }",
        "expected Box<Bool>",
    );
}

#[test]
fn infers_parameters_from_the_declared_interface() {
    let source = r#"
        interface Reader<T> { func read() -> T }
        class NumberReader: Reader<Int32> { func read() -> Int32 { return 1 } }
        func read<T, R: Reader<T>>(source: R) -> T { return source.read() }
        func check() { let result = read(NumberReader()) }
    "#;
    let ast = parse(0, source, "js").unwrap();
    meta_sema::analyze(ast, "js").unwrap();
}

#[test]
fn validates_associated_value_declarations() {
    let source = "export enum Event<T> { case idle, pair(T, T), named(id: Int32, T) }";
    meta_sema::analyze(parse(0, source, "js").unwrap(), "js").unwrap();
    rejects("enum A { case x(String), x }", "duplicate enum case");
    rejects(
        "enum A { case x(Int32, value0: Bool) }",
        "associated value label",
    );
    rejects("enum A { case x(tag: Bool) }", "associated value label");
    rejects("enum A { case x(Missing) }", "unknown type");
    rejects(
        "data class S {} export enum A { case x(S) }",
        "non-exported type",
    );
    rejects(
        "enum A { case x(B<A>) } data class B<T> { let x: T }",
        "recursive",
    );
}

#[test]
fn checks_case_constructors() {
    let source = "enum Box<T> { case empty, pair(T, key: String) }";
    for (body, reason) in [
        ("let x = .empty", "expected enum type"),
        ("let x = Box.empty", "cannot infer"),
        ("let x: Box<Int32> = .pair(true, \"a\")", "expected Int32"),
        (
            "let x = Box.pair(1, other: \"a\")",
            "expected argument label",
        ),
        ("let x = Box.pair(1)", "expected 2"),
        ("let x = Box<Int32>.empty()", "omit parentheses"),
        ("let x = Box<Int32>.unknown", "unknown enum case"),
    ] {
        rejects(&format!("{source} func f() {{ {body} }}"), reason);
    }
    let source = format!(
        "{source} func f() -> Box<Int32> {{
        let a = Box.pair(1, key: \"a\")
        let b = Box<Int32>.empty
        let c: Box<String> = .pair(\"x\", \"y\")
        return .pair(2, \"z\")
    }}"
    );
    meta_sema::analyze(parse(0, &source, "js").unwrap(), "js").unwrap();
}

#[test]
fn checks_nested_pattern_coverage_and_binding_scopes() {
    let source = "enum Bit { case off, on } enum Pair<T> { case both(T, T) }
        func f(p: Pair<Bit>) { switch p {";
    let check = |arms: &str| format!("{source} {arms} }} }}");
    rejects(
        &check("case .both(.on, _): case .both(_, .on):"),
        "missing .both(.off, .off)",
    );
    rejects(
        &check("case .both(.on, _): case .both(.off, _): case _:"),
        "unreachable case",
    );
    rejects(&check("case .both(x, x):"), "duplicate local");
    rejects(&check("case .both(x):"), "expected 2 associated");
    rejects(&check("case .both(_, x): x = .off"), "immutable");
    rejects(
        &check("case .both(_, .on): case .both(.off, .on):"),
        "unreachable case",
    );
    rejects(
        &check("case .both(_, .on): case .both(x, .off): let y = missing"),
        "unknown value",
    );
    assert!(
        parse(0, &check("case both:"), "js")
            .unwrap_err()
            .message
            .contains("must start with '.'")
    );
}

#[test]
fn guards_do_not_prove_coverage() {
    rejects(
        "func f(x: Bool) { switch x { case true where true: case false: } }",
        "missing true",
    );
    rejects(
        "func f(x: Bool) { switch x { case true: case true where false: case false: } }",
        "unreachable",
    );
    rejects("func f(x: Int32) { switch x { case 3: } }", "missing _");
    rejects(
        "func f(x: Int32) { switch x { case null: default: } }",
        "literal pattern",
    );
    rejects(
        "func f(x: String) { switch x { case \"a\": case \"a\": default: } }",
        "unreachable",
    );
    rejects(
        "func f(x: Bool) { switch x { case _ where 1: default: } }",
        "expected Bool",
    );
    rejects(
        "async func g() -> Bool { return true } async func f(x: Bool) { switch x { case _ where await g(): default: } }",
        "synchronous",
    );
    rejects(
        "enum A { case x(Int32), y } func f(a: A) { if case .x(v) = a {} else { let z = v } }",
        "unknown value",
    );
    let source = "func f(b: Bool?) { switch b { case true: case false: case null: } }";
    meta_sema::analyze(parse(0, source, "js").unwrap(), "js").unwrap();
}

#[test]
fn checks_switch_expression_results() {
    rejects(
        "func f(x: Bool) { let y = switch x { case true: 1 case false: false } }",
        "expected Int32",
    );
    rejects(
        "func f(x: Bool) -> Int32 { return switch x { case false: 1 } }",
        "missing true",
    );
    rejects(
        "func g() {} func f() { let y = switch true { default: g() } }",
        "requires a value",
    );
    let source = "enum Value<T> { case none, item(T) }
        func f(x: Bool) -> Value<Int32> {
            return switch x { case true: .item(42) case false: .none }
        }";
    meta_sema::analyze(parse(0, source, "js").unwrap(), "js").unwrap();
}

#[test]
fn equality_checks_all_specialized_payloads() {
    let source = "enum Choice<T> { case first(T), second(String) }";
    let valid = format!("{source} func f(x: Choice<Int32>) -> Bool {{ return .first(1) == x }}");
    meta_sema::analyze(parse(0, &valid, "js").unwrap(), "js").unwrap();
    rejects(
        &format!(
            "{source} class C {{}} func f(x: Choice<C>) -> Bool {{ return x != .second(\"abc\") }}"
        ),
        "invalid operands",
    );
}

#[test]
fn wide_patterns_skip_unconstrained_columns() {
    let fields = "Bool, ".repeat(2048);
    let wildcards = "_, ".repeat(2048);
    let source = format!(
        "enum Wide {{ case row({fields}Bool) }}
        func f(x: Wide) {{ switch x {{
            case .row({wildcards}true):
            case .row({wildcards}false):
        }} }}"
    );
    meta_sema::analyze(parse(0, &source, "js").unwrap(), "js").unwrap();
}

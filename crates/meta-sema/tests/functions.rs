use meta_ir::Module;
use meta_syntax::Result;

fn check(source: &str) -> Result<Module> {
    meta_sema::analyze(meta_syntax::parse(0, source, "test")?, "test")
}

fn rejects(source: &str, expected: &str) {
    let diagnostic = check(source).unwrap_err();
    assert!(diagnostic.message.contains(expected), "{diagnostic}");
}

#[test]
fn dispatches_by_inputs_and_contextualizes_references() {
    check(
        r#"
        func demo() {
            let x: Bool = send(value: 42)
            let y: String = send(42.0)
            let ref: (Float64) -> String = send
            let a: String = send(1, 2, "x")
            let b: Int32 = send(1, 2, false)
            let c: Bool = pick(1)
            let d: String = pick("x")
            let e: Int32 = pick<Int32>(1)
        }
        func send(value: Float64) -> String { return "float" }
        func send(value: Int32) -> Bool { return true }
        func send(a: Int32, b: Int32, value: String) -> String { return value }
        func send(a: Int32, b: Int32, value: Bool) -> Int32 { return a }
        func pick<T>(value: T) -> T { return value }
        func pick(value: Int32) -> Bool { return true }
    "#,
    )
    .unwrap();
}

#[test]
fn resolves_each_initializer_and_specialized_interface_method() {
    let module = check(
        r#"
        interface Reader<T> { @operator("[]") func read(key: T) -> Int32 }
        interface Both: Reader<String> { @operator("[]") func read(key: Int32) -> String }
        class Doc: Both {
            let x: Int32
            init(value: String) { this.x = 0 }
            init(value: Int32) { this.x = value }
            func read(key: Int32) -> String { return "ok" }
            func read(key: String) -> Int32 { return this.x }
        }
        func demo() {
            let doc = Doc("text")
            let s: String = doc.read(0)
            let n: Int32 = doc.read("name")
            let m: Int32 = Doc(value: 42)["x"]
            let t: String = doc[1]
        }
    "#,
    )
    .unwrap();
    assert_eq!(module.types["Doc"].initializers.len(), 2);
}

#[test]
fn rejects_duplicate_or_ambiguous_inputs() {
    for source in [
        "func f(a: Int32) {} func f(b: Int32) -> Bool { return true }",
        "func f<T>(x: T) {} func f<U>(x: U) {}",
        "class C { init(x: Int32) {} init(y: Int32) {} }",
        "interface I { func run(x: String) async func run(x: String) }",
    ] {
        rejects(source, "duplicate overload");
    }
    let methods = "func f(v: Int32?) {} func f(v: String?) {}";
    rejects(
        &format!("{methods} func test() {{ f(null) }}"),
        "ambiguous overload",
    );
    rejects(
        &format!("{methods} func test() {{ f(false) }}"),
        "no matching overload",
    );
    rejects(
        &format!("{methods} func test() {{ let x = f }}"),
        "expected function type",
    );
    rejects(
        "func f(a: Bool?, b: Bool) {} func f(a: Bool, b: Bool?) {} func test() { f(true, true) }",
        "ambiguous overload",
    );
    rejects(
        "func f(v: Int32) {} data class f {}",
        "duplicate or reserved",
    );
}

#[test]
fn generic_parameters_belong_to_their_own_declaration() {
    let module = check(
        r#"
        func pick<T>(x: T, y: Int32) -> T { return x }
        func pick<T>(x: T, y: String) -> T { return pick(x, 42) }
        func demo() -> Bool { return pick(true, "other") }
    "#,
    )
    .unwrap();
    let group = module.functions.overloads("pick");
    assert_ne!(group[0].type_params, group[1].type_params);
}

#[test]
fn contextual_syntax_and_async_checks_follow_input_selection() {
    let source = r#"
        enum Status { case ready, busy }
        func accept(value: Status) -> Bool { return true }
        func accept(value: (Int32) -> Int32) -> Bool { return false }
        func accept(value: Int32) -> Int32 { return value }
        async func accept(value: String) -> String { return value }
        async func use() -> String {
            let first = accept(.ready)
            let second = accept({ x in x + 1 })
            let third = accept(42)
            return await accept("hi")
        }
    "#;
    check(source).unwrap();
    rejects(
        &format!("{source} func missing() {{ let x = accept(\"x\") }}"),
        "requires await",
    );
    rejects(
        &format!("{source} async func extra() {{ let x = await accept(42) }}"),
        "synchronous call",
    );
}

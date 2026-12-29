use meta_ir::{Module, Ty};
use meta_syntax::Result;

fn check(source: &str) -> Result<Module> {
    meta_sema::analyze(meta_syntax::parse(0, source, "test")?, "test")
}

#[test]
fn projected_types_are_relative_to_the_actual_receiver() {
    let module = check(include_str!("../../../tests/fixtures/Values.meta")).unwrap();
    let first = &module.functions["first"];
    assert_eq!(module.describe(first.result), "S.Item?");
    let subst = [(first.type_params[0], module.types["Span"].ty)]
        .into_iter()
        .collect();
    assert_eq!(
        module.tcx.substitute(first.result, &subst),
        module.tcx.optional(Ty::I32)
    );
}

#[test]
fn aliases_can_refer_to_other_members_and_specialized_witnesses() {
    check(
        "
        struct Element {}
        interface I { type Value func read() -> Value }
        class C<T>: I {
            type Value = Element
            type Element = T
            let x: Value
            init(x: T) { this.x = x }
            func read() -> T { return this.x }
        }
        func read<T: I>(x: T) -> T.Value { return x.read() }
        func run() -> C<Int32>.Value { return read(C(42)) }
    ",
    )
    .unwrap();
}

#[test]
fn bounds_and_mutation_are_checked_on_witnesses() {
    for (src, message) in [
        (
            "interface I { type X } struct S: I {}",
            "missing associated type",
        ),
        (
            "interface I { type X } struct S: I { type X = Missing }",
            "unknown type",
        ),
        ("interface I { type X type X }", "duplicate"),
        ("struct S { type A = B type B = A }", "cyclic"),
        ("interface I { type X: Int32 }", "must be an interface"),
        (
            "interface I { type X: P } interface P {} class C: I { type X = Int32 }",
            "does not satisfy",
        ),
        (
            "interface I {} func f<T: I>(x: T) -> T.Missing { return x }",
            "unknown associated type",
        ),
        (
            "interface I { func go() } struct S: I { mutating func go() {} }",
            "does not satisfy",
        ),
        (
            "interface I { func go(x: inout Int32) } struct S: I { func go(x: Int32) {} }",
            "does not satisfy",
        ),
        ("class C { mutating func f() {} }", "mutating"),
        ("mutating func f() {}", "mutating"),
        ("struct S<T> { func f<T>(x: T) {} }", "shadows"),
    ] {
        assert!(check(src).unwrap_err().message.contains(message), "{src}");
    }
    check(
        "
        interface I { mutating func go() }
        class C: I { func go() {} }
        struct V: I { func go() {} }
    ",
    )
    .unwrap();
}

#[test]
fn disjoint_writes_need_independent_stored_fields() {
    let declarations = "
        func exchange(x: inout Int32, y: inout Int32) {}
        interface Two { var a: Int32 var b: Int32 }
        struct Pair: Two { var a: Int32 var b: Int32 }
        class Box { var pair: Pair = Pair(1, 2) }
    ";
    for source in [
        "func f<P: Two>(p: inout P) { exchange(&p.a, &p.b) }",
        "func f(box: Box) { exchange(&box.pair.a, &box.pair.b) }",
    ] {
        let error = check(&format!("{declarations} {source}")).unwrap_err();
        assert!(error.message.contains("overlapping"), "{error}");
    }
    check(&format!(
        "{declarations} func f(p: inout Pair) {{ exchange(&p.a, &p.b) }}"
    ))
    .unwrap();
}

#[test]
fn writes_require_mutable_storage_and_exclusive_access() {
    let types = "
        struct S { var x: Int32 mutating func bump() { this.x += 1 } }
        struct Outer { var s: S }
        func bump(x: inout Int32) { x += 1 }
        func both(x: inout Int32, y: inout Int32) {}
        func read(x: Int32) {}";
    for (body, message) in [
        ("let a = S(1); a.bump()", "immutable"),
        ("s.x = 1", "immutable"),
        ("let a = Outer(S(1)); a.s.bump()", "immutable"),
        ("let a = 1; bump(&a)", "immutable"),
        ("var a = 1; bump(a)", "requires '&'"),
        ("var a = 1; read(&a)", "unexpected '&'"),
        ("bump(&1)", "writable storage"),
        ("bump(1)", "requires '&'"),
        ("both(&n, &n)", "overlapping"),
        ("let f = bump", "direct call"),
        ("let f: () -> Int32 = { return n }", "capture an inout"),
    ] {
        let src = format!("{types} func test(s: S, n: inout Int32) {{ {body} }}");
        let err = check(&src).unwrap_err();
        assert!(err.message.contains(message), "{body}: {err}");
    }
    for (source, message) in [
        (
            "struct S { mutating func f() { replace(&this) } } func replace(x: inout S) {}",
            "receiver itself",
        ),
        (
            "struct S { var i: Int32 mutating func f() -> () -> Int32 { return { this.i } } }",
            "capture a mutating receiver",
        ),
        (
            "func f(v: inout Int32?) {} func run() { var n = 1; f(&n) }",
            "exactly",
        ),
    ] {
        assert!(
            check(source).unwrap_err().message.contains(message),
            "{source}"
        );
    }
    check(&format!(
        "{types} func test(n: inout Int32) {{
        var a = Outer(S(0))
        a.s.bump()
        bump(&a.s.x)
        bump(&n)
    }}"
    ))
    .unwrap();
}

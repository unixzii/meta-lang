use meta_ir::Module;
use meta_syntax::Result;

fn check(source: &str) -> Result<Module> {
    let module = meta_syntax::parse(0, source, "test")?;
    meta_sema::analyze(module, "test")
}

#[test]
fn collection_names_have_no_special_meaning() {
    let error = check("func foo(x: List<Int32>) {}").unwrap_err();
    assert!(error.message.contains("unknown type 'List'"));
    check("data class List { let flag: Bool } func map(x: List) -> Bool { return x.flag }")
        .unwrap();
}

#[test]
fn generic_interface_inheritance_and_bounds() {
    check(
        r#"
        interface Source<T> { func read() -> T }
        interface Cell<E>: Source<E> { func write(value: E) }
        class Box<Item>: Cell<Item> {
            private var value: Item
            init(initial: Item) { this.value = initial }
            func read() -> Item { return this.value }
            func write(value: Item) { this.value = value }
        }
        func read<T, S: Source<T>>(s: S) -> T { return s.read() }
        func use() -> Int32 {
            let box = Box(1)
            box.write(42)
            return read(box)
        }
    "#,
    )
    .unwrap();
}

#[test]
fn rejects_invalid_requirements_and_substitutions() {
    for (source, message) in [
        ("interface A: B {} interface B: A {}", "cycle"),
        ("interface A { func f() } class B: A {}", "missing method"),
        (
            "interface A<T> { func f() -> T } class B: A<Bool> { func f() -> Int32 { return 1 } }",
            "does not satisfy",
        ),
        (
            "interface A<T> {} interface B<T>: A<T> {} func g<U: A<Bool>>(v: U) {} func f<V: B<Int32>>(v: V) { g(v) }",
            "does not satisfy A<Bool>",
        ),
        (
            "interface A { var x: Bool } class B: A { let x: Bool = true }",
            "does not satisfy",
        ),
        (
            "interface A { func read() } interface B: A { func write() } func f<T: A>(x: T) { x.write() }",
            "unknown method",
        ),
        (
            "interface A {} func f() { let a = A() }",
            "cannot construct",
        ),
    ] {
        let err = check(source).unwrap_err();
        assert!(err.message.contains(message), "{source}: {err}");
    }
}

#[test]
fn explicit_indexing_and_iteration_share_a_generic_receiver() {
    check(
        r#"
        interface Shelf<T>: Iterable<T> {
            @operator("[]") func get(slot: String) -> T
            @operator("[]=") func set(slot: String, item: T)
        }
        func rotate<T, S: Shelf<T>>(items: S) {
            for item in items { items["a"] = items["b"] }
        }
    "#,
    )
    .unwrap();
}

#[test]
fn generic_function_bounds_are_checked_at_definition_and_call() {
    for (source, reason) in [
        ("func read<T: Int32>(x: T) {}", "must be an interface"),
        (
            "interface A {} func read<T: A>(x: T) { x.missing() }",
            "unknown method",
        ),
        (
            "interface A {} func read<T: A>(x: T) {} func f() { read(1) }",
            "does not satisfy",
        ),
        (
            "interface A {} export func read<T: A>(x: T) {}",
            "non-exported type",
        ),
        ("interface A<X> {} func read<T: A<T>>(x: T) {}", "recursive"),
    ] {
        let err = check(source).unwrap_err();
        assert!(err.message.contains(reason), "{source}: {err}");
    }
}

#[test]
fn distinct_generic_arguments_cannot_be_conflated() {
    check(
        r#"
        interface Reader<K, V> { @operator("[]") func get(key: K) -> V }
        interface Item<V, K>: Reader<K, V> {}
        func read<K, V, R: Reader<K, V>>(access: R, key: K) -> V { return access[key] }
        func use<I: Item<Int32, String>>(item: I) { let n = read(item, "count"); let result = n + 1 }
    "#,
    )
    .unwrap();
}

#[test]
fn type_parameters_are_scoped_and_instances_are_canonical() {
    let module = check(
        "data class A<T> { let value: T }
         data class B<T> { let value: T }
         func f(a: A<Int32>, b: A<Int32>) {}",
    )
    .unwrap();
    let a = module.types["A"].type_params[0];
    let b = module.types["B"].type_params[0];
    assert_ne!(a, b);
    let subst = [(a, meta_ir::Ty::I32)].into_iter().collect();
    assert_eq!(module.tcx.substitute(b, &subst), b);
    let params = &module.functions["f"].params;
    assert_eq!(params[0].ty, params[1].ty);
    assert_eq!(
        module.tcx.substitute(module.types["A"].ty, &subst),
        params[0].ty
    );
    assert_eq!(module.describe(params[0].ty), "A<Int32>");
}

#[test]
fn larger_type_argument_lists_keep_order_during_substitution() {
    let module = check(
        "data class Triple<A, B, C> { let a: A let b: B let c: C }
         func build() -> Triple<Int32, String, Bool> {
             let value = Triple(a: 1, b: \"x\", c: true)
             return value
         }",
    )
    .unwrap();
    let ty = module.functions["build"].result;
    assert_eq!(module.describe(ty), "Triple<Int32, String, Bool>");
    assert_eq!(
        &*module.args(ty),
        &[meta_ir::Ty::I32, meta_ir::Ty::TEXT, meta_ir::Ty::BOOL]
    );
}

fn collections(source: &str) -> Result<Module> {
    let mut module = meta_syntax::parse(0, source, "test")?;
    meta_syntax::parse_library(
        &mut module,
        1,
        include_str!("../../../stdlib/Collections.meta"),
        "test",
    )?;
    meta_sema::analyze(module, "test")
}

#[test]
fn converges_across_cycles_and_substitutes_arguments_on_every_edge() {
    let m = collections(
        "class Link<T> { var node: Node<T>? = null }
         class Node<K> { var link: Link<K>? = null var table: Map<K,Bool>? = null }
         data class Free<T> { let x: T }
         interface I<A> {}
         class Req<T, U: I<T>> {}
         data class Nested<X, Y> { let a: Req<List<Y>, X> }
         interface Source<E> { type Cursor: Iterator<E> & MapKey }
         data class Reader<T, C>: Source<T> { type Cursor = C }",
    )
    .unwrap();
    for (name, index, expected) in [
        ("Free", 0, vec![]),
        ("Link", 0, vec!["MapKey"]),
        ("Node", 0, vec!["MapKey"]),
        ("Nested", 0, vec!["I<List<Y>>"]),
        ("Reader", 1, vec!["Iterator<T>", "MapKey"]),
    ] {
        let p = m.types[name].type_params[index];
        let bounds: Vec<_> = m.bounds(p).into_iter().map(|b| m.describe(b)).collect();
        assert_eq!(bounds, expected, "{name}");
    }
}

#[test]
fn associated_contracts_cannot_be_strengthened_by_consumers() {
    for (source, message) in [
        (
            "interface I { type X } data class S: I {}",
            "missing associated type",
        ),
        (
            "interface I { type X } data class S: I { type X = Missing }",
            "unknown type",
        ),
        ("interface I { type X type X }", "duplicate"),
        ("data class S { type A = B type B = A }", "cyclic"),
        ("interface I { type X: Int32 }", "must be an interface"),
        (
            "interface I { type X: P } interface P {} class C: I { type X = Int32 }",
            "does not satisfy",
        ),
        (
            "interface I {} func f<T: I>(x: T) -> T.Missing { return x }",
            "unknown associated type",
        ),
        ("data class S<T> { func f<T>(x: T) {} }", "shadows"),
        (
            "interface I { type K } interface Child: I { func map() -> Map<K,Bool> }",
            "type K: MapKey",
        ),
        (
            "interface I { type K: MapKey & Comparable } data class S: I { type K = Bool }",
            "does not satisfy Comparable",
        ),
        (
            "interface I<T> {} class C<T: I<Int32> & I<String>> {}",
            "conflicting specializations",
        ),
        (
            "interface I<T> {} class C<T: I<List<T>>> {}",
            "recursively expanding",
        ),
        (
            "class C<T: MapKey & MapKey> {}",
            "duplicate interface bound",
        ),
    ] {
        let error = collections(source).unwrap_err();
        assert!(error.message.contains(message), "{source}: {error}");
    }
    let module = collections("interface I { type K func table() -> Map<K, Int32> }").unwrap();
    let k = &module.types["I"].associated["K"];
    assert_eq!(k.bounds, vec![module.types["MapKey"].ty]);
}

#[test]
fn method_witnesses_compare_full_specialized_bound_sets() {
    let prefix = "interface I<T> { func f<U: Iterator<T> & MapKey>(x: U) -> T }";
    for (bounds, valid) in [
        ("MapKey & Iterator<String>", true),
        ("Iterator<Int32> & MapKey", false),
        ("MapKey", false),
        ("MapKey & Iterator<String> & Comparable", false),
    ] {
        let source = format!(
            "{prefix} data class D: I<String> {{
                func f<V: {bounds}>(x: V) -> String {{ return \"\" }}
            }}"
        );
        assert_eq!(check(&source).is_ok(), valid, "{source}");
    }
}

#[test]
fn inherited_self_is_the_concrete_receiver_even_through_a_diamond() {
    let source = "
        interface Root { func merge(other: Self) -> Self }
        interface Left: Root {}
        interface Right: Root {}
        interface Both: Left, Right {}
        data class N: Both { func merge(other: N) -> N { return other } }
        func run<T: Both>(v: T) -> T { return v.merge(v) }
        func test() -> N { return run(N()) }";
    let module = check(source).unwrap();
    let root = module.types["Root"].ty;
    assert_eq!(
        module
            .interfaces(&module.types["N"].ty)
            .iter()
            .filter(|&&v| v == root)
            .count(),
        1
    );
    let m = &module.types["Root"].methods["merge"];
    let receiver = module.types["N"].ty;
    let subst = module.member_subst(root, receiver);
    assert_eq!(module.tcx.substitute(m.params[0].ty, &subst), receiver);
    assert_eq!(module.tcx.substitute(m.result, &subst), receiver);
}

#[test]
fn traversal_requires_the_actual_protocol_and_a_complete_cursor() {
    for (source, reason) in [
        ("class Bad: Traversable<Int32> {}", "implement"),
        (
            "interface Tag: Traversable<Int32> {} class Bad: Tag {}",
            "implement",
        ),
        ("interface Tag: MapKey {} data class Bad: Tag {}", "MapKey"),
        ("class Bad: Iterable<Int32> {}", "missing associated"),
        (
            "class Bad: Iterator<Int32> { func next() -> Int32 { return 1 } }",
            "missing method",
        ),
        (
            "class Bad: Iterator<Int32> { private func hasNext() -> Bool {return false} func next() -> Int32 {return 0} }",
            "does not satisfy",
        ),
        (
            "class Bad: Iterable<Int32> { type Cursor = Int32 func iterator() -> Int32 { return 0 } }",
            "Iterator<Int32>",
        ),
        (
            "class Bad: Iterable<Int32>, Traversable<String> {}",
            "conflicting specializations",
        ),
        (
            "class C { func iterator() -> Int32 { return 1 } } func f(c: C) { for x in c {} }",
            "Traversable",
        ),
        (
            "func f<T: Traversable<Int32>>(x: T) { x.iterator() }",
            "unknown method",
        ),
        ("func f(x: List<Int32>) { x.iterator() }", "unknown method"),
        (
            "func f(x: MutableList<Int32>) { for v in x { x.add(v) } }",
            "during traversal",
        ),
    ] {
        let err = collections(source).unwrap_err();
        assert!(err.message.contains(reason), "{source}: {err}");
    }
}

#[test]
fn foreach_retains_all_three_iteration_plans_through_inlining() {
    use meta_ir::{Intrinsic, Iteration, Stmt, Ty};
    let mut m = collections(
        "interface Left: Iterable<Int32> {}
         interface Right: Iterable<Int32> {}
         interface Both: Left, Right {}
         class CursorImpl: Iterator<Int32> {
             func next() -> Int32 { return 1 }
             func hasNext() -> Bool { return false }
         }
         data class Range: Both {
             type Cursor = CursorImpl
             func iterator() -> CursorImpl { return CursorImpl() }
         }
         inline func twice(x: Int32) -> Int32 { return x * 2 }
         func visit<S: Traversable<Int32>>(s: S, items: MutableList<Int32>) {
             for x in s { items.add(twice(x)) }
             for x in Range() { if x > 5 { break } }
             for x in items.toList() { items.add(x) }
         }",
    )
    .unwrap();
    meta_ir::expand_inline(&mut m).unwrap();
    let f = &m.functions["visit"];
    let plan = |i: usize| {
        let Stmt::ForEach { element, plan, .. } = &f.body[i] else {
            panic!()
        };
        assert_eq!(*element, Ty::I32);
        plan
    };
    assert!(matches!(plan(0), Iteration::Generic(bound)
        if m.intrinsic(*bound) == Some(Intrinsic::Traversable)));
    let Iteration::Iterator {
        iterator,
        has_next,
        next,
    } = plan(1)
    else {
        panic!()
    };
    assert_eq!(iterator.owner.as_deref(), Some("Range"));
    assert_eq!(
        (has_next.name.as_str(), next.name.as_str()),
        ("hasNext", "next")
    );
    assert!(matches!(plan(2), Iteration::Intrinsic(Intrinsic::List)));
}

#[test]
fn core_protocol_spelling_does_not_confer_intrinsic_status() {
    let m = collections(
        "interface MapKey {}
         data class Local: MapKey {}
         func use<T: MapKey>(value: T) {}
         func test() { use(Local()) }",
    )
    .unwrap();
    assert_eq!(m.types["MapKey"].meta.intrinsic, None);
    let key = m.types["Map"].type_params[0];
    assert_eq!(
        m.intrinsic(m.bounds(key)[0]),
        Some(meta_ir::Intrinsic::MapKey)
    );
    let err = collections(
        "interface MapKey {} data class Local: MapKey {} func f(d: Map<Local, Int32>) {}",
    )
    .unwrap_err();
    assert!(err.message.contains("does not satisfy"));
}

#[test]
fn bounds_are_scoped_to_their_declaration_and_preserve_symbolic_self() {
    for (source, reason) in [
        (
            "interface I<E> {}
          data class Bound<T:I<E>, E> {}
          data class Outer<P> { func f<X>(q: Bound<P, X>) {} }",
            "outside its declaration",
        ),
        (
            "interface I { type K: MapKey }
          interface J { type K: Comparable }
          func f<T: I & J>(x: T, y: T.K) {}",
            "ambiguous inherited associated type",
        ),
        (
            "interface X<A> { func f<U>(arg: U) }
          interface Y { func f<V>(arg: V) }
          interface Z: X<Int32>, Y {}",
            "ambiguous inherited requirement",
        ),
    ] {
        let error = check(source).unwrap_err();
        assert!(error.message.contains(reason), "{source}: {error}");
    }
    let m = check(
        "interface Holder<A> {}
         interface Source<T> { type Key: Holder<Self> }
         class KeyImpl: Holder<Storage> {}
         class Storage: Source<Int32> { type Key = KeyImpl }",
    )
    .unwrap();
    let source = &m.types["Source"];
    let bound = m.bounds(source.associated["Key"].ty)[0];
    assert_eq!(m.describe(bound), "Holder<Self>");
    let concrete = m.types["Storage"].ty;
    let subst = m.member_subst(m.interfaces(&concrete)[0], concrete);
    assert_eq!(
        m.describe(m.tcx.substitute(bound, &subst)),
        "Holder<Storage>"
    );
}

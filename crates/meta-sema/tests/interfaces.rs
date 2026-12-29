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
    check("struct List { let flag: Bool } func map(x: List) -> Bool { return x.flag }").unwrap();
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
            "does not satisfy U: A<Bool>",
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
fn explicit_indexing_and_conventional_iteration_use_ordinary_methods() {
    check(
        r#"
        interface Cursor<T> {
            func hasNext() -> Bool
            mutating func next() -> T
        }
        interface Shelf<T> {
            type Iter: Cursor<T>
            func iterator() -> Iter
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
        "struct A<T> { let value: T }
         struct B<T> { let value: T }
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
        "struct Triple<A, B, C> { let a: A let b: B let c: C }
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

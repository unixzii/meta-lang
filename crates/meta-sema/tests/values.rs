use meta_ir::{Conversion, Module, Node, Stmt, Target, Ty};
use meta_syntax::Result;

fn check(source: &str) -> Result<Module> {
    meta_sema::analyze(meta_syntax::parse(0, source, "test")?, "test")
}

#[test]
fn copy_keeps_field_indices_in_argument_evaluation_order() {
    let module = check(
        "class Box { var count: Int32 = 0 }
         data class Item { let id: Int32 let owner: Box let done: Bool }
         func finish(x: Item) -> Item {
             x.owner.count += 1
             return x.copy(done: true, id: x.owner.count)
         }",
    )
    .unwrap();
    let f = &module.functions["finish"];
    let Stmt::Return(Some(id)) = f.body[1] else {
        panic!()
    };
    let Node::Call {
        target: Target::Copy(fields),
        receiver: Some(receiver),
        args,
        ..
    } = &f.pool.nodes[id].node
    else {
        panic!()
    };
    assert_eq!(fields, &[2, 0]);
    assert_eq!(f.pool.nodes[*receiver].ty, module.types["Item"].ty);
    let args = &f.pool.nodes[*args];
    assert_eq!(args.len(), 2);
    assert_eq!((args[0].ty, args[1].ty), (Ty::BOOL, Ty::I32));
}

#[test]
fn data_fields_are_bound_once_and_reference_fields_preserve_identity() {
    let declarations = "
        class Box { var count: Int32 = 0 }
        data class Item {
            let id: Int32
            let owner: Box
            init(i: Int32, box: Box) {
                this.id = i
                this.owner = box
            }
            let next: Int32 { return this.id + 1 }
            func increment() { this.owner.count += 1 }
        }";
    check(&format!(
        "{declarations}
        func f() -> Bool {{
            let x = Item(1, Box())
            var y = x
            y = y.copy(id: y.next)
            y.increment()
            return sameIdentity(x.owner, y.owner)
        }}"
    ))
    .unwrap();
    for body in [
        "x = Item(2, Box())",
        "x.id = 0",
        "var y = x; y.owner = Box()",
        "x.next = 1",
        "x.copy(42)",
        "x.copy(id: 1, id: 2)",
        "x.copy(next: 5)",
        "x.copy(id: false)",
        "sameIdentity(x, x)",
    ] {
        let source = format!("{declarations} func f(x: Item) {{ {body} }}");
        assert!(check(&source).is_err(), "{body}");
    }
}

#[test]
fn data_equality_checks_the_specialized_fields() {
    let declarations = "data class Pair<T> { let key: T let name: String? }";
    check(&format!(
        "{declarations} func f(a: Pair<Int32>, b: Pair<Int32>) -> Bool {{ return a == b }}"
    ))
    .unwrap();
    assert!(
        check(&format!(
            "{declarations} class Box {{}} func f(a: Pair<Box>) -> Bool {{ return a == a }}"
        ))
        .is_err()
    );
}

#[test]
fn numeric_literals_round_only_after_resolving_their_type() {
    let module = check(
        "func f(x: Float64) {
            let a: Int64 = 9007199254740993
            let b: Int64 = -9223372036854775808
            let c: UInt64 = 18446744073709551615
            let d: Float32 = 1.0000000596046448
            let e = -1 + x
            let g = x + -1
            let h = min(1, x)
            let i = min(x, 1)
            let j = Float64(2147483648)
            let k = Float64(5 / 2)
        }",
    )
    .unwrap();
    let f = &module.functions["f"];
    let value = |index: usize| {
        let Stmt::Local { value, .. } = f.body[index] else {
            panic!()
        };
        &f.pool.nodes[value]
    };
    for (i, expected) in [9007199254740993, i64::MIN as i128, u64::MAX as i128]
        .into_iter()
        .enumerate()
    {
        assert!(matches!(value(i).node, Node::Int(n) if n == expected));
    }
    let Node::Float(d) = value(3).node else {
        panic!()
    };
    assert_eq!((d as f32).to_bits(), 0x3f800001);
    for i in 4..10 {
        assert_eq!(value(i).ty, Ty::F64);
    }
    let Node::Call {
        target: Target::Convert(Conversion::Cast),
        args,
        ..
    } = value(9).node
    else {
        panic!()
    };
    assert_eq!(f.pool.nodes[args][0].ty, Ty::I32);
}

#[test]
fn projected_types_follow_concrete_aliases_and_generic_substitutions() {
    let module = check(
        "data class Element {}
         interface I { type Value func read() -> Value }
         class C<T>: I {
             type Value = Element
             type Element = T
             let x: Value
             init(x: T) { this.x = x }
             func read() -> T { return this.x }
         }
         func read<S: I>(x: S) -> S.Value? { return x.read() }
         func run() -> C<Int32>.Value? { return read(C(42)) }",
    )
    .unwrap();
    let f = &module.functions["read"];
    assert_eq!(module.describe(f.result), "S.Value?");
    let concrete = module.tcx.substitute(
        module.types["C"].ty,
        &[(module.types["C"].type_params[0], Ty::I32)]
            .into_iter()
            .collect(),
    );
    let subst = [(f.type_params[0], concrete)].into_iter().collect();
    assert_eq!(
        module.tcx.substitute(f.result, &subst),
        module.tcx.optional(Ty::I32)
    );
}

#[test]
fn computed_properties_can_witness_reads_but_require_a_unique_value_member() {
    check(
        "interface Counted { let count: Int32 }
         data class Bits: Counted { let count: Int32 { return 8 } }
         func read<T: Counted>(x: T) -> Int32 { return x.count }
         func run() -> Int32 { return Bits().count + read(Bits()) }",
    )
    .unwrap();
    for (member, reason) in [
        (
            "let n: Int32 { return 1 } func n(x: Bool) {}",
            "cannot be overloaded",
        ),
        ("async let n: Int32 { return 1 }", "invalid modifier"),
        ("let n: Unit {}", "must return a value"),
    ] {
        let source = format!("class Box {{ {member} }}");
        let err = check(&source).unwrap_err();
        assert!(err.message.contains(reason), "{source}: {err}");
    }
}

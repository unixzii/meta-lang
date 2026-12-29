use meta_syntax::ast::{Binary, ExprKind, ItemKind, StmtKind};
use meta_syntax::{Source, parse};

#[test]
fn nested_directives_keep_original_locations() {
    let input = r#"#if other
not Meta
#elseif future
#if other
not Meta
#else
export func selected() -> Int32 { return 1 }
#endif
#else
bad
#endif"#;
    let module = parse(3, input, "future").unwrap();
    assert_eq!(module.items.len(), 1);
    let item = &module.items[0];
    assert!(item.modifiers.export);
    assert_eq!(item.name.span.file, 3);
    assert_eq!(
        item.name.span.start as usize,
        input.find("selected").unwrap()
    );
}

#[test]
fn strings_and_comments_do_not_start_directives() {
    let source = r##"/*
#if hidden
*/
func s() -> String { return "#if swift // literal" }
"##;
    let module = parse(0, source, "js").unwrap();
    assert_eq!(module.items.len(), 1);
}

#[test]
fn malformed_conditions_are_diagnostics() {
    for source in [
        "#if swift\n",
        "#else",
        "#endif",
        "#if x\n#else\n#else\n#endif",
        "#if",
    ] {
        assert!(parse(0, source, "x").is_err(), "{source}");
    }
}

#[test]
fn operator_precedence_is_structural() {
    let module = parse(0, "func f() -> Int32 { return 2 + 3 * 4 }", "t").unwrap();
    let ItemKind::Function(f) = &module.items[0].kind else {
        panic!()
    };
    let StmtKind::Return(Some(value)) = &module.items[0].tree.statements[f.body.unwrap()][0].kind
    else {
        panic!()
    };
    let ExprKind::Binary(Binary::Add, _, rhs) = &module.items[0].tree.exprs[*value].kind else {
        panic!()
    };
    assert!(matches!(
        module.items[0].tree.exprs[*rhs].kind,
        ExprKind::Binary(Binary::Mul, _, _)
    ));
}

#[test]
fn generic_calls_do_not_consume_comparison_operators() {
    let source = "func f(x: Int32, y: Int32) -> Bool { return x<y && y>id<Int32>(x) }";
    parse(0, source, "t").unwrap();
}

#[test]
fn malformed_unicode_and_truncated_source_have_carets() {
    for source in [
        r#"func f() { return "\u{d800}" }"#,
        "func f(",
        "func f() {\n",
        "func f() { /*",
    ] {
        let err = parse(0, source, "t").unwrap_err();
        let rendered = err.render(&[Source {
            path: "test.meta".into(),
            text: source.into(),
        }]);
        assert!(rendered.contains('^'), "{rendered}");
    }
}

#[test]
fn columns_count_scalars_instead_of_utf8_bytes() {
    let source = "func f() { \"\u{e9}\" $ }";
    let err = parse(0, source, "t").unwrap_err();
    let rendered = err.render(&[Source {
        path: "u.meta".into(),
        text: source.into(),
    }]);
    assert!(rendered.starts_with("u.meta:1:16:"), "{rendered}");
}

#[test]
fn parser_limits_recursion() {
    let source = format!(
        "func f() {{ return {}1{} }}",
        "(".repeat(120),
        ")".repeat(120)
    );
    assert!(
        parse(0, &source, "t")
            .unwrap_err()
            .message
            .contains("limit")
    );
}

#[test]
#[cfg(target_pointer_width = "64")]
fn file_indices_cannot_wrap() {
    assert!(
        parse(usize::MAX, "", "test")
            .unwrap_err()
            .message
            .contains("too many")
    );
}

#[test]
fn files_share_a_symbol_table_but_retain_distinct_spans() {
    let mut module = parse(0, "func a(value: Int32) {}", "js").unwrap();
    meta_syntax::parse_into(&mut module, 1, "func b(value: Int32) {}", "js").unwrap();
    let names: Vec<_> = module
        .items
        .iter()
        .map(|item| {
            let ItemKind::Function(f) = &item.kind else {
                unreachable!()
            };
            f.params[0].name
        })
        .collect();
    assert_eq!(names[0].symbol, names[1].symbol);
    assert_ne!(names[0].span.file, names[1].span.file);
    assert_eq!(&module.symbols[names[0].symbol], "value");
}

#[test]
fn nested_calls_keep_contiguous_argument_lists() {
    let module = parse(0, "func f() { outer(one(), two(3, 4), five()) }", "js").unwrap();
    let decl = &module.items[0];
    let ItemKind::Function(f) = &decl.kind else {
        panic!()
    };
    let StmtKind::Expr(root) = decl.tree.statements[f.body.unwrap()][0].kind else {
        panic!()
    };
    let ExprKind::Call { args, .. } = decl.tree.exprs[root].kind else {
        panic!()
    };
    let args = &decl.tree.arguments[args];
    assert_eq!(args.len(), 3);
    let ExprKind::Call { args: inner, .. } = decl.tree.exprs[args[1].value].kind else {
        panic!()
    };
    assert_eq!(decl.tree.arguments[inner].len(), 2);
}

#[test]
fn await_binds_to_the_call_before_arithmetic() {
    let input = "async func f(op: async () -> Int32) -> Int32 { return await op() + 1 }";
    let module = parse(3, input, "swift").unwrap();
    let decl = &module.items[0];
    let ItemKind::Function(f) = &decl.kind else {
        panic!()
    };
    assert!(decl.modifiers.is_async && f.params[0].ty.is_async);
    let StmtKind::Return(Some(id)) = decl.tree.statements[f.body.unwrap()][0].kind else {
        panic!()
    };
    let ExprKind::Binary(Binary::Add, lhs, _) = decl.tree.exprs[id].kind else {
        panic!()
    };
    let expr = &decl.tree.exprs[lhs];
    assert!(matches!(expr.kind, ExprKind::Await(_)));
    assert_eq!(expr.span.file, 3);
    assert_eq!(
        &input[expr.span.start as usize..expr.span.end as usize],
        "await op()"
    );
    for invalid in [
        "async async func f() {}",
        "func f(op: async Int32) {}",
        "func f(op: async (Int32)) {}",
        "async func f() { await }",
        "func f() { let x = async 1 }",
    ] {
        assert!(parse(0, invalid, "swift").is_err(), "{invalid}");
    }
}

#[test]
fn intersections_and_projection_syntax_preserve_all_requirements() {
    let source = "interface P<T: MapKey & Comparable> {
            type E
            type C: Read<E> & Show
            func take<U: P<T> & Writable>(x: U.E)
        }
        data class S: P<Int32> {
            type E = Int32
            type C = Cursor
            let pair: E { return 2 }
        }";
    let module = parse(0, source, "test").unwrap();
    let ItemKind::Nominal(p) = &module.items[0].kind else {
        panic!()
    };
    assert_eq!(module.items[0].generics[0].bounds.len(), 2);
    assert!(p.associated[0].bounds.is_empty());
    let c = &p.associated[1];
    assert!(c.ty.is_none());
    assert_eq!(c.bounds.len(), 2);
    assert_eq!(c.bounds[0].args[0].name.symbol, p.associated[0].name.symbol);
    assert_eq!(p.methods[0].generics[0].bounds.len(), 2);
    let ItemKind::Nominal(s) = &module.items[1].kind else {
        panic!()
    };
    assert_eq!(s.kind, meta_syntax::ast::Kind::Data);
    assert!(s.associated[1].ty.is_some());
    assert!(s.methods[0].modifiers.getter);
    assert!(s.fields.is_empty());
}

#[test]
fn rejects_invalid_intersections_and_removed_syntax() {
    for source in [
        "interface P { type X: }",
        "interface P { type X: A & }",
        "data class S<T: A && B> {}",
        "data class S { type X = }",
        "func f(x: T.) {}",
        "func f<T: & A>() {}",
        "struct S {}",
        "mutating func f() {}",
        "func f(x: inout Int32) {}",
        "func f() { g(&x) }",
        "external class C",
        "class C { var n: Int32 { return 1 } }",
    ] {
        let error = parse(4, source, "test").unwrap_err();
        assert_eq!(error.span.file, 4, "{source}");
    }
    let error = parse(0, "@requires(K, mapKey) class C<K> {}", "test").unwrap_err();
    assert!(error.message.contains("K: MapKey"));
}

#[test]
fn numeric_tokens_survive_parsing_without_rounding() {
    let source = "func f() { g(18446744073709551615, 1.0000000596046448) }";
    let module = parse(0, source, "test").unwrap();
    let tree = &module.items[0].tree;
    let args = tree.arguments.as_slice();
    let ExprKind::Integer(integer) = tree.exprs[args[0].value].kind else {
        panic!()
    };
    let ExprKind::Float(decimal) = tree.exprs[args[1].value].kind else {
        panic!()
    };
    assert_eq!(tree.strings[integer], "18446744073709551615");
    assert_eq!(tree.strings[decimal], "1.0000000596046448");
}

#[test]
fn inactive_bindings_only_affect_surviving_declarations() {
    let source = "#if swift\n@native(\"A\")\n#endif\nclass A {}\n#if swift\n@native(\"B\")\nclass B {}\n#endif\nclass C {}";
    let js = parse(0, source, "js").unwrap();
    assert_eq!(js.items.len(), 2);
    assert!(js.items[0].modifiers.inactive_native);
    assert!(!js.items[1].modifiers.inactive_native);
    let swift = parse(0, source, "swift").unwrap();
    assert_eq!(swift.items.len(), 3);
    assert!(swift.items.iter().all(|i| !i.modifiers.inactive_native));

    let mixed = r#"
#if swift
@native("OnlySwift") class OnlySwift {}
#endif
class A {}
#if swift
@native (
    "HostB"
) /* platform name */
#endif
class B {}
"#;
    let js = parse(0, mixed, "js").unwrap();
    assert!(!js.items[0].modifiers.inactive_native);
    assert!(js.items[1].modifiers.inactive_native);
}

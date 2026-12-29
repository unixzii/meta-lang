use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use meta_backend::{Backend, CodegenContext, Output};

struct Project(PathBuf);

impl Project {
    fn new(source: &str) -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "metac-test-{}-{}",
            std::process::id(),
            ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let project = Self(dir);
        project.file("Test.meta", source);
        project
    }

    fn file(&self, name: &str, source: &str) {
        fs::write(self.0.join(name), source).unwrap();
    }

    fn compile(&self, target: &str) -> Result<String, String> {
        let backend = metac::backends()
            .into_iter()
            .find(|b| b.name() == target)
            .unwrap();
        metac::compile(&self.0.join("Test.meta"), "Test", backend.as_ref())
            .map(|files| files.into_iter().next().unwrap().contents)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_metac"));
        command.current_dir(&self.0).arg("Test.meta");
        command
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn native_bindings_are_target_local() {
    let p = Project::new("#if swift\n@native(\"Host.Base\")\n#endif\nclass Base");
    assert!(p.compile("swift").unwrap().contains("import Host"));
    let err = p.compile("js").unwrap_err();
    assert!(
        err.contains("Test.meta:4:7:") && err.contains("target 'js'"),
        "{err}"
    );
}

#[test]
fn target_specific_options_are_checked() {
    let p = Project::new("@native(\"Base\", module: \"./host.mjs\") class Base");
    assert!(p.compile("js").unwrap().contains("from \"./host.mjs\""));
    assert!(
        p.compile("swift")
            .unwrap_err()
            .contains("unsupported @native option")
    );
    let p = Project::new("@native(\"Host.run\") func run()");
    assert!(p.compile("swift").unwrap_err().contains("callable name"));
}

#[test]
fn inline_arguments_are_hygienic_and_evaluated_once() {
    let p = Project::new(
        r#"
        @native("nextValue") func next() -> Int32
        inline func double(x: Int32) -> Int32 { return x + x }
        export inline func evaluate() -> Int32 { return double(next()) }
    "#,
    );
    for target in ["swift", "js"] {
        let generated = p.compile(target).unwrap();
        assert_eq!(generated.matches("nextValue()").count(), 1, "{generated}");
        assert!(!generated.contains("double("));
        assert!(
            !generated.contains("=>") && !generated.contains(" in "),
            "{generated}"
        );
        assert!(
            generated
                .lines()
                .any(|line| line.contains(" = ") && line.contains("nextValue()")),
            "{generated}"
        );
        assert!(generated.contains("evaluate("));
    }
}

#[test]
fn inline_cycles_are_diagnostics() {
    let p = Project::new(
        "inline func a() -> Int32 { return b() } inline func b() -> Int32 { return a() }",
    );
    assert!(p.compile("js").unwrap_err().contains("recursive inline"));
    let p = Project::new("inline func a() -> Int32 { let n = 1; return n }");
    assert!(p.compile("swift").unwrap_err().contains("one expression"));
}

#[test]
fn imports_are_relative_and_deduplicated() {
    let p = Project::new(
        "import \"Types.meta\"\nimport \"./Types.meta\"\nexport func make() -> Point { return Point(42) }",
    );
    p.file("Types.meta", "export data class Point { let x: Int32 }");
    for target in ["swift", "js"] {
        let first = p.compile(target).unwrap();
        assert_eq!(first, p.compile(target).unwrap());
        assert!(first.contains(" Point "));
    }
}

#[test]
fn javascript_expands_indexed_mutations_into_local_reads_and_writes() {
    let p = Project::new(
        r#"
        @native("nextKey") func key() -> Int32
        class Slot<T> {
            var item: T
            init(x: T) { this.item = x }
            @operator("[]") func read(i: Int32) -> T { return this.item }
            @operator("[]=") func write(i: Int32, value: T) { this.item = value }
        }
        export func update() -> Int32 {
            let pair = Slot(Slot(41))
            pair[key()][key()] += 1
            return pair.item.item
        }
    "#,
    );
    let js = p.compile("js").unwrap();
    let body = js.split_once("export function update() {").unwrap().1;
    assert_eq!(body.matches("nextKey()").count(), 2, "{body}");
    assert_eq!(body.matches(".read(").count(), 2, "{body}");
    assert_eq!(body.matches(".write(").count(), 1, "{body}");
    for allocation in ["=>", "get value()", ".push(", "new Promise"] {
        assert!(!body.contains(allocation), "{body}");
    }
}

#[test]
fn map_keys_are_checked_at_every_specialization() {
    for key in [
        "Point",
        "Box",
        "State",
        "String?",
        "List<Int32>",
        "() -> Int32",
        "Unit",
    ] {
        let source = format!(
            "import Collections
            data class Point {{ let x: Int32 }}
            class Box {{}}
            enum State {{ case empty }}
            func test() {{ let map = mapOf<{key}, Bool>() }}"
        );
        reject_on_both(&source, "mapOf.K");
    }
    for source in [
        "data class S { let items: List<Map<Point, Int32>> }",
        "func f(value: Map<Point, Int32>) {}",
        "func f() { let value: Map<Point, Int32> = mapOf() }",
        "func f() { let x = mapOf<String, Map<Point, Bool>>() }",
        "data class Key<K: MapKey> { let k: K } func f() { let x = Key(Point(1)) }",
        "enum E<K: MapKey> { case some(K) } func f() { let x = E.some(Point(1)) }",
        "func use<K: MapKey>(k: K) {} func f() { use(Point(1)) }",
        "data class S { func use<K: MapKey>(k: K) {} } func f() { S().use(Point(1)) }",
        "interface Store { type Key func load() -> Map<Key, Int32> } data class S: Store { type Key = Point }",
    ] {
        reject_on_both(
            &format!("import Collections\ndata class Point {{ let x: Int32 }}\n{source}"),
            "does not satisfy MapKey",
        );
    }
}

#[test]
fn map_key_requirements_follow_declarations_but_do_not_escape_bodies() {
    reject_on_both(
        "import Collections
         func use(x: Repository<List<Int32>>) {}
         data class Repository<ID> { let cache: Cache<ID> }
         data class Cache<K> { let values: Map<K, String> }",
        "Repository.ID -> Cache.K -> Map.K",
    );
    for body in [
        "let x = mapOf<T, Int32>()",
        "let x: Map<T, Int32> = mapOf()",
        "let x = store(key)",
    ] {
        reject_on_both(
            &format!(
                "import Collections
            func store<K: MapKey>(key: K) -> K {{ return key }}
            func use<T>(key: T) {{ {body} }}"
            ),
            "T: MapKey",
        );
    }
    reject_on_both(
        "import Collections
         interface Source { type Key }
         func use<S: Source>(values: Map<S.Key, Bool>) {}",
        "type Key: MapKey' to interface 'Source'",
    );
}

#[test]
fn map_key_constraints_are_independent_of_native_bindings_and_overloads() {
    let p = Project::new(
        "data class Map<K, V> { let key: K let value: V }
         data class Point { let x: Int32 }
         func choose<T: MapKey>(item: T) -> Int32 { return 1 }
         func choose<T>(item: Map<T, Int32>) -> Int32 { return item.value }
         export func run() -> Int32 { return choose(Map(Point(1), 2)) }",
    );
    for target in ["swift", "js"] {
        p.compile(target).unwrap();
    }
    reject_on_both(
        r#"@native("Storage") data class Table<V, ID: MapKey>
           data class Entry { let id: Int32 }
           func use(t: Table<String, Entry>) {}"#,
        "Table.ID",
    );
}

#[test]
fn map_key_inference_preserves_parameter_identity_and_handles_cycles() {
    let project = Project::new(
        "import Collections
         interface Hashable {}
         class Link<T> { var other: Node<T>? = null }
         class Node<K> { var next: Link<K>? = null var table: Map<K, Bool>? = null }
         data class Free<T> { let value: T }
         interface Source { type Key: MapKey }
         data class KeySource<K>: Source { type Key = K let value: K }
         func make<S: Source>(s: S) -> Map<S.Key, String> { return mapOf() }
         func use() {
             let free = Free(listOf(1))
             let keys = make(KeySource(1))
             let a = mapOf<Bool, String>()
             let b = mapOf<UInt8, String>()
             let c = mapOf<Float32, String>()
             let d = mapOf<Float64, String>()
         }",
    );
    let swift = project.compile("swift").unwrap();
    for expected in [
        "class Link<T: Swift.Hashable>",
        "class Node<K: Swift.Hashable>",
        "struct Free<T>",
        "struct KeySource<K: Swift.Hashable>",
        "associatedtype Key: Swift.Hashable",
    ] {
        assert!(swift.contains(expected), "{expected}");
    }
    assert!(!swift.contains("AnyHashable"));
    project.compile("js").unwrap();
}

#[test]
fn rejects_untrusted_bindings_and_unsupported_conformances() {
    for (source, error) in [
        ("@requires(K, mapKey) data class S<K> {}", "K: MapKey"),
        (r#"@intrinsic("list") data class Fake<T> {}"#, "reserved"),
        (
            r#"@literal("integer", inferred: yes) data class Fake {}"#,
            "reserved",
        ),
        (
            r#"@native("Host") class Host { @native("go") func go() {} }"#,
            "Meta body",
        ),
        ("class C { func f() }", "bodyless function"),
        ("class Box: MapKey {}", "MapKey"),
        ("interface Key: MapKey {} data class D: Key {}", "MapKey"),
        (
            "interface I { func f<T>(x: T) } data class S: I { func f<T: MapKey>(x: T) {} }",
            "method does not satisfy",
        ),
    ] {
        reject_on_both(source, error);
    }
}

#[test]
fn immutable_snapshots_expose_only_reads() {
    for (body, reason) in [
        ("func change(x: List<Int32>) { x.add(5) }", "unknown method"),
        (
            "func change(x: Map<String, Bool>) { x[\"a\"] = true }",
            "no operator '[]='",
        ),
        ("func change(x: Set<Int32>) { x.add(5) }", "unknown method"),
        (
            "func change(x: List<List<Int32>>) { x[0].clear() }",
            "unknown method",
        ),
        (
            "func f(a: List<Int32>) -> Bool { return sameIdentity(a, a) }",
            "compatible references",
        ),
        (
            "func f(x: MutableList<Int32>) { for n in x { x.add(n) } }",
            "during traversal",
        ),
        (
            "func f(x: MutableMap<Int32, Bool>) { for n in x { x.clear() } }",
            "during traversal",
        ),
        (
            "func f(x: MutableMap<Int32, Bool>) { for n in x { x[n.key] = false } }",
            "during traversal",
        ),
        (
            "func f(x: MutableMap<Int32, Bool>) { for n in x { x.set(n.key, false) } }",
            "during traversal",
        ),
        (
            "func f(x: MutableSet<Int32>) { for n in x { x.remove(n) } }",
            "during traversal",
        ),
    ] {
        reject_on_both(&format!("import Collections\n{body}"), reason);
    }
    let p = Project::new(
        "import Collections
         class Box { var value: Int32 = 0 }
         func change(x: MutableList<Box>) -> Bool {
             let alias = x
             let snapshot = x.toList()
             for value in snapshot { value.value += 1 alias.add(value) }
             return sameIdentity(x, alias)
         }",
    );
    for target in ["js", "swift"] {
        p.compile(target).unwrap();
    }
}

#[test]
fn native_collection_abi_and_direct_loops_are_visible_in_outputs() {
    let p = Project::new(
        "import Collections
         export func doubled(values: List<Int32>) -> List<Int32> {
             let result = mutableListOf<Int32>()
             for value in values { result.add(value * 2) }
             return result.toList()
         }
         export func counts<K: MapKey>(d: Map<K, Int32>) -> Map<K, Int32> { return d }
         export func gather(s: Set<String>) -> Set<String> { return s }",
    );
    let js = p.compile("js").unwrap();
    assert!(js.contains("for (const value of ") && js.contains("Math.imul(value, 2)"));
    let swift = p.compile("swift").unwrap();
    for expected in [
        "doubled(_ values: [Int32]) -> [Int32]",
        "counts<K: Swift.Hashable>(_ d: [K: Int32]) -> [K: Int32]",
        "Swift.Set<String>",
        "for value in values",
        "value &*",
    ] {
        assert!(swift.contains(expected), "{expected}\n{swift}");
    }
    assert!(p.command().args(["-t", "js"]).status().unwrap().success());
    let types = fs::read_to_string(p.0.join("generated/Test.d.ts")).unwrap();
    for expected in [
        "doubled(values: ReadonlyArray<number>): ReadonlyArray<number>",
        "K extends string | number | boolean | bigint",
        "ReadonlyMap<K, number>",
        "ReadonlySet<string>",
    ] {
        assert!(types.contains(expected), "{expected}\n{types}");
    }
    for output in [&js, &swift, &types] {
        for removed in [
            "ListIterator",
            "class List<",
            "interface MapKey",
            "protocol MapKey",
        ] {
            assert!(!output.contains(removed), "{removed}\n{output}");
        }
    }
}

#[test]
fn json_only_accepts_typed_reads_and_explicit_builder_inputs() {
    for (body, diagnostic) in [
        ("func f(v: JSONValue) { v[0] = v }", "no operator '[]='"),
        (
            "func f(v: JSONValue) -> JSONValue { return v[true] }",
            "no matching operator '[]'",
        ),
        (
            "func f(a: JSONArrayBuilder) { a.add(null) }",
            "no matching overload for 'add'",
        ),
        (
            "func f(o: JSONObjectBuilder, s: String?) { o[\"s\"] = s }",
            "no matching operator '[]='",
        ),
    ] {
        let p = Project::new(&format!("import JSON\n{body}"));
        for target in ["js", "swift"] {
            let error = p.compile(target).unwrap_err();
            assert!(error.contains(diagnostic), "{target}: {error}");
        }
    }
}

#[test]
fn check_and_failure_leave_output_untouched() {
    let p = Project::new("export func number() -> Int32 { return 1 }");
    assert!(
        p.command()
            .args(["-t", "js", "--check"])
            .status()
            .unwrap()
            .success()
    );
    assert!(!p.0.join("generated").exists());
    assert!(p.command().args(["-t", "js"]).status().unwrap().success());
    let path = p.0.join("generated/Test.mjs");
    let prior = fs::read(&path).unwrap();
    p.file("Test.meta", "func bad() { missing() }");
    assert!(
        !p.command()
            .args(["-t", "js"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(fs::read(&path).unwrap(), prior);
    assert!(
        !p.command()
            .args(["-t", "unknown"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn custom_backend_receives_selected_libraries_and_controls_the_complete_output() {
    struct TestBackend;
    impl Backend for TestBackend {
        fn name(&self) -> &'static str {
            "future"
        }
        fn generate(&self, context: &CodegenContext<'_>) -> meta_syntax::Result<Vec<Output>> {
            assert!(context.module.functions.contains_key("selected"));
            assert_eq!(
                context.libraries,
                &["Core", "Prelude", "JSON"].map(String::from).into()
            );
            Ok(vec![Output {
                name: format!("{}.target", context.name),
                contents: "backend-owned output".into(),
            }])
        }
    }
    let p = Project::new("#if future\nimport JSON\nfunc selected() {}\n#else\ninvalid\n#endif");
    let output = metac::compile_with_options(
        &p.0.join("Test.meta"),
        "Entry",
        &TestBackend,
        metac::Options {
            no_prelude: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].name, "Entry.target");
    assert_eq!(output[0].contents, "backend-owned output");
}

#[test]
fn backends_emit_imported_native_libraries_once_per_output() {
    let p = Project::new(
        r#"
        import "Shared.meta"
        import JSON
        #if js
        import Concurrency
        #elseif swift
        import SIMD
        #endif
        "#,
    );
    p.file("Shared.meta", "import JSON");
    let js = metac::compile(&p.0.join("Test.meta"), "Test", &meta_javascript::JavaScript).unwrap();
    let output = |name: &str| {
        js.iter()
            .find(|o| o.name == name)
            .unwrap()
            .contents
            .as_str()
    };
    assert_eq!(output("Test.d.ts"), output("Test.d.mts"));
    for code in [output("Test.mjs"), output("Test.d.ts")] {
        assert_eq!(code.matches("export class JSONValue").count(), 1);
        assert_eq!(code.matches("export class Task").count(), 1);
        assert!(!code.contains("__metaSIMDLane"));
    }
    let swift = p.compile("swift").unwrap();
    assert_eq!(swift.matches("public final class JSONValue").count(), 1);
    assert_eq!(swift.matches("public typealias Float32x4").count(), 1);
    assert!(!swift.contains("public final class Task"));
}

#[test]
fn standard_library_is_source_only() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.file_name().unwrap().to_string_lossy().starts_with('.') {
            assert_eq!(path.extension().unwrap(), "meta");
        }
    }
}

#[test]
fn native_member_collisions_and_invalid_storage_are_diagnostics() {
    let p = Project::new(r#"@native("Host", storage: arc) class Host"#);
    assert!(p.compile("js").unwrap_err().contains("storage: gc"));
    p.compile("swift").unwrap();

    let p = Project::new(
        r#"@native("Host") class Host {
        @native("width") let x: Int32
        @native("width") let y: Int32
    }"#,
    );
    for target in ["js", "swift"] {
        assert!(
            p.compile(target)
                .unwrap_err()
                .contains("duplicate native member")
        );
    }
}

#[test]
fn initializer_and_inline_visibility_cannot_leak_private_state() {
    let p = Project::new("class C { init() { publish(this) } } func publish(c: C) {}");
    assert!(p.compile("js").unwrap_err().contains("publish this"));
    let p = Project::new(
        "class C { private let n: Int32 = 0; inline func get() -> Int32 { return this.n } }",
    );
    assert!(
        p.compile("swift")
            .unwrap_err()
            .contains("non-public member")
    );
}

#[test]
fn nested_inline_calls_remap_template_and_caller_nodes() {
    let p = Project::new(
        r#"
        data class Pair<T> { let first: T let second: T }
        inline func swap<T>(pair: Pair<T>) -> Pair<T> {
            return Pair(first: pair.second, second: pair.first)
        }
        inline func head<T>(pair: Pair<T>) -> T { return swap(pair).first }
        func make(x: Int32) -> Pair<Int32> { return Pair(first: x, second: x + 1) }
        export func run(x: Int32) -> Int32 { return head(make(x + 2)) }
        "#,
    );
    for target in ["js", "swift"] {
        let source = p.compile(target).unwrap();
        assert!(!source.contains("swap(") && !source.contains("head("));
        assert_eq!(source.matches("make(").count(), 2, "{source}");
        assert!(source.contains(".second"));
    }
}

#[test]
fn closure_scopes_and_capture_diagnostics() {
    let cases = [
        (
            "func f(x: Int32) { let c = { [weak x] in } }",
            "weak capture requires",
        ),
        (
            "data class S { func f() { let c = { [weak this] in } } }",
            "weak capture requires",
        ),
        (
            "class C { func f() { let c = { [weak this] in this.f() } } }",
            "unwrap 'C?'",
        ),
        (
            "class C { func f() { let c = { [weak this] in if let this { this.f() } this.f() } } }",
            "unwrap 'C?'",
        ),
        (
            "class C { func f() { let c = { [weak self] in } } }",
            "unknown value 'self'",
        ),
        (
            "func f() { let c = { [weak this] in } }",
            "missing receiver",
        ),
        (
            "func f(x: Int32) { let c = { [x, x] in } }",
            "duplicate capture",
        ),
        (
            "func f() { let c = { [a = 1, b = a] in } }",
            "unknown value 'a'",
        ),
        (
            "func f() { var x = 1 let c = { [x] in x = 2 } }",
            "immutable",
        ),
        (
            "func f() { let c: (Int32) -> Int32 = { [x = 1] x in x } }",
            "duplicate closure",
        ),
        (
            "func f() { let c = { x in x } }",
            "cannot infer closure parameter",
        ),
        (
            "func f() { let c: () -> Int32 = { x in x } }",
            "parameter count",
        ),
        (
            "func f() { let c: () -> Int32 = { true } }",
            "expected Int32",
        ),
        (
            "func f() { let c: () -> Int32 = { if true { return 1 } } }",
            "not all closure paths",
        ),
        (
            "func f() { while true { let c = { break } } }",
            "invalid loop control",
        ),
        (
            "func f(handler: (() -> Unit)?) { handler() }",
            "not callable",
        ),
        (
            "func f(handler: (Int32) -> Unit) { handler(true) }",
            "expected Int32",
        ),
        (
            "class C {} export func f(handler: (C) -> Unit) {}",
            "non-exported type",
        ),
        (
            "class C { var x: Int32 = 0 init() { let c = { this.x } } }",
            "publish this",
        ),
    ];
    for (source, message) in cases {
        let p = Project::new(source);
        for target in ["swift", "js"] {
            let error = p.compile(target).unwrap_err();
            assert!(error.contains(message), "{source}\n{error}");
        }
    }
}

#[test]
fn closure_signatures_and_control_flow_are_unambiguous() {
    let p = Project::new(
        r#"
        func test(value: Int32, predicate: (Int32) -> Bool) -> Bool {
            return predicate(value)
        }
        func check(self: Int32?) -> Bool {
            let compare = { (a: Int32, b: Int32) in a < b }
            if let self {
                if (test(self) { x in compare(x, 2) }) { return true }
                while test(self, { x in x > 3 }) { return false }
            }
            return false
        }
        export func nested() -> (() -> Unit) -> Unit {
            return { callback in callback() }
        }
        "#,
    );
    for target in ["swift", "js"] {
        p.compile(target).unwrap();
    }
}

fn reject_on_both(source: &str, message: &str) {
    let p = Project::new(source);
    for target in ["swift", "js"] {
        let error = p.compile(target).unwrap_err();
        assert!(error.contains(message), "{source}\n{error}");
    }
}

#[test]
fn async_signatures_are_distinct_and_unit_specializes_generics() {
    let p = Project::new(
        "data class Box<T> { let result: T async func value() -> T { return this.result } }
         func same<T>(x: T) -> T { return x }
         func test(x: Box<Unit>) -> Box<Unit> { return same<Box<Unit>>(x) }
         async func load() -> Int32 { return 1 }
         func reference() -> async () -> Int32 { return same(load) }",
    );
    for target in ["swift", "js"] {
        p.compile(target).unwrap();
    }
    for (source, message) in [
        (
            "func f() {} func test() { let g: async () -> Unit = f }",
            "expected async",
        ),
        (
            "async func f() {} func test() { let g: () -> Unit = f }",
            "found async",
        ),
        ("class C { async init() {} }", "cannot be async"),
        (
            "inline async func f() -> Int32 { return 1 }",
            "cannot be async",
        ),
        (
            "interface I { async func f() } class C: I { func f() {} }",
            "does not satisfy",
        ),
        ("func f() {} func g() { let x = f() }", "cannot hold Unit"),
        ("async data class Bad {}", "invalid modifier"),
        ("class C { async var x: Int32 = 0 }", "field"),
    ] {
        reject_on_both(source, message);
    }
}

#[test]
fn await_is_explicit_and_local_to_the_enclosing_callable() {
    let prelude = r#"
        async func read() -> Int32 { return 7 }
        func sync() -> Int32 { return 1 }
        func accept(op: () -> Unit) {}
        func keep<T>(op: async () -> T) -> async () -> T { return op }
    "#;
    for (body, message) in [
        ("func f() { await read() }", "await requires an async"),
        ("async func f() { read() }", "requires await"),
        ("async func f() { await sync() }", "synchronous call"),
        ("async func f() { await 1 }", "await requires an async call"),
        ("async func f() { let op = read op() }", "requires await"),
        (
            "async func f() { accept { await read() } }",
            "await requires an async",
        ),
        (
            "async func f() { let op = { await read() } }",
            "await requires an async",
        ),
        ("func f() { accept(async { }) }", "found async"),
        (
            "async func f() { await keep { await read() } }",
            "synchronous call",
        ),
        (
            "async func f() { await (await read()) }",
            "await requires an async call",
        ),
        (
            r#"class C { @operator("[]") async func get(n: Int32) -> Int32 { return n } } func f(c: C) { let x = c[0] }"#,
            "must be synchronous",
        ),
        (
            "class C { init() { await read() } }",
            "await requires an async",
        ),
        (
            "class C { var n: Int32 = await read() }",
            "initializers require",
        ),
        (
            r#"@native("Base") open class Base { init() open async func run() }
            class Sub: Base { init(): super() {} override func run() {} }"#,
            "override does not match",
        ),
    ] {
        reject_on_both(&format!("{prelude}\n{body}"), message);
    }
    let p = Project::new(&format!(
        "{prelude}\n{}",
        r#"
        async func example() -> Int32 {
            let op = keep { await read() }
            let add = async { x: Int32 in x + await op() }
            return await add(await read())
        }
    "#
    ));
    for target in ["js", "swift"] {
        p.compile(target).unwrap();
    }
}

#[test]
fn lower_async_functions_and_lazy_inline_arguments() {
    let p = Project::new(
        r#"
        @native("fetch") async func load() -> Int32
        inline func twice(x: Int32) -> Int32 { return x + x }
        export async func run(cached: Int32?, op: async (Int32) -> Int32) -> Int32 {
            let value = cached ?? twice(await load())
            return await op(value)
        }
        "#,
    );
    for target in ["swift", "js"] {
        let generated = p.compile(target).unwrap();
        assert_eq!(generated.matches("await fetch()").count(), 1, "{generated}");
        assert!(!generated.contains("twice("));
        if target == "swift" {
            assert!(generated.contains("await __metaCoalesce(cached,"));
            assert!(generated.contains("nonisolated(nonsending) func run"));
        } else {
            assert!(generated.contains("export async function run"));
            assert!(generated.contains("cached ??"));
        }
    }
}

#[test]
fn task_handles_use_ordinary_generic_bindings() {
    let p = Project::new(
        r#"
        import Concurrency
        func make() -> Task<Unit> { return launch {} }
        func forward() -> Task<Unit> { return make() }
        func unrelated() {}
        export async func run() {
            let task = forward()
            await task.value()
            await task.value()
        }
        "#,
    );
    let swift = p.compile("swift").unwrap();
    assert!(swift.contains("func forward(__metaIsolation: isolated"));
    assert!(swift.contains("func unrelated()"));
    assert!(swift.contains("launch(isolation: __metaIsolation"));
    assert!(swift.contains("forward(__metaIsolation: #isolation)"));
    assert!(swift.contains("-> Task<Void>"));
    let js = p.compile("js").unwrap();
    assert_eq!(js.matches("await task.value()").count(), 2);
    assert_eq!(js.matches("export function launch(").count(), 1);
    let custom = Project::new("data class Task<T> { let result: T } func launch() {}");
    assert!(
        !custom
            .compile("swift")
            .unwrap()
            .contains("_Concurrency.Task")
    );
    assert!(!custom.compile("js").unwrap().contains("Promise.resolve()"));
    reject_on_both(
        "import Concurrency func f() { let t = launch { 1 } t.value() }",
        "requires await",
    );
    reject_on_both(
        "import Concurrency func f() { let t = launch { 1 } t.cancel() }",
        "unknown method",
    );
}

#[test]
fn prelude_is_an_ordinary_idempotent_import() {
    let p = Project::new(
        "import Prelude enum E { case test } export func f() -> Result<Int32, String> { return .err(\"bad\") }",
    );
    assert_eq!(
        p.compile("swift").unwrap().matches("enum Result<").count(),
        1
    );
    let p = Project::new("func f() -> Result<Int32, String> { return .ok(1) }");
    assert!(p.compile("js").unwrap().contains("Result.ok(1)"));
    let output = p
        .command()
        .args(["-t", "js", "--check", "--no-prelude"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown type 'Result'"));
    let p = Project::new("enum Result { case custom }");
    assert!(
        p.command()
            .args(["-t", "swift", "--check", "--no-prelude"])
            .status()
            .unwrap()
            .success()
    );
    for name in ["ok", "err"] {
        let p = Project::new(&format!(
            "func f() -> Result<Int32, Int32> {{ return {name}(1) }}"
        ));
        assert!(p.compile("js").unwrap_err().contains("unknown function"));
    }
}

#[test]
fn inline_subscripts_preserve_native_targets_and_evaluate_arguments_once() {
    let p = Project::new(
        r#"
        @native("Backing") class Storage {
            @operator("[]")
            @native("readSlot")
            func read(index: Int32) -> Int32
            @operator("[]=")
            #if swift
            @native("writeSlot(at:value:)")
            #elseif js
            @native("writeSlot")
            #endif
            func write(index: Int32, value: Int32)
        }
        class Wrapper {
            let backing: Storage
            init(value: Storage) { this.backing = value }
            @operator("[]") inline func load(i: Int32) -> Int32 { return this.backing[i] }
            @operator("[]=") inline func save(i: Int32, x: Int32) { this.backing[i] = x }
        }
        @native("nextStorage") func storage() -> Storage
        @native("nextIndex") func index() -> Int32
        @native("nextValue") func value() -> Int32
        export func run() -> Int32 {
            Wrapper(storage())[index()] = value()
            return Wrapper(storage())[0]
        }
    "#,
    );
    for target in ["js", "swift"] {
        let code = p.compile(target).unwrap();
        assert!(
            !code.contains(".save(") && !code.contains(".load("),
            "{code}"
        );
        assert_eq!(code.matches("nextStorage()").count(), 2, "{code}");
        assert_eq!(code.matches("nextIndex()").count(), 1, "{code}");
        assert_eq!(code.matches("nextValue()").count(), 1, "{code}");
        assert_eq!(code.matches(".readSlot(").count(), 1, "{code}");
        assert_eq!(code.matches(".writeSlot(").count(), 1, "{code}");
        assert!(code.find("nextStorage()") < code.find("nextIndex()"));
        assert!(code.find("nextIndex()") < code.find("nextValue()"));
        if target == "swift" {
            assert!(code.contains(".writeSlot(at: "), "{code}");
        }
    }
    reject_on_both(
        "func read() -> Int32 { return 1 } inline func discard() { read() }",
        "one Unit call",
    );
}

#[test]
fn numeric_literals_and_conversions_respect_the_destination_type() {
    for (source, message) in [
        ("func f() -> UInt8 { return 256 }", "outside UInt8"),
        ("func f() -> UInt8 { return -1 }", "outside UInt8"),
        ("func f() -> UInt8 { return 1.5 }", "expected UInt8"),
        ("func f() -> Float32 { return 1e40 }", "outside Float32"),
        ("func f(n: Int32) -> UInt8 { return n }", "expected UInt8"),
        (
            "func f(x: Float64) -> Float32 { return x }",
            "expected Float32",
        ),
        (
            "func f(x: UInt8) -> Float32 { return x }",
            "expected Float32",
        ),
        (
            "func f(x: UInt8, y: Int32) { let a = x + y }",
            "invalid operands",
        ),
        ("func f(x: Float32) { let a = x % 2 }", "invalid operands"),
        ("func f() { let a = UInt8(1.25) }", "integer argument"),
        ("func f() { let a = Float32(false) }", "numeric argument"),
        (
            "func f(x: UInt8) { switch x { case 256: return default: return } }",
            "pattern outside UInt8",
        ),
    ] {
        reject_on_both(source, message);
    }
}

#[test]
fn simd_operators_require_matching_lanes_and_read_only_subscripts() {
    for (source, message) in [
        (
            "func f(a: Float32x4, b: Int32x4) -> Float32x4 { return a + b }",
            "expected Float32x4, found Int32x4",
        ),
        (
            "func f(a: Float32x4, n: Float64) -> Float32x4 { return a * n }",
            "no matching operator '*' on 'Float32x4'",
        ),
        (
            "func f(a: UInt8x16) -> UInt8x16 { return a * 256 }",
            "no matching operator '*' on 'UInt8x16'",
        ),
        ("func f(a: UInt8x16) { a[0] = 0 }", "has no operator '[]='"),
    ] {
        reject_on_both(&format!("import SIMD\n{source}"), message);
    }
}

#[test]
fn javascript_emits_only_the_arithmetic_helpers_it_uses() {
    let p = Project::new("export func calc(x: Int32) -> Float64 { return Float64(x * 2) + 0.1 }");
    let js = p.compile("js").unwrap();
    assert!(js.contains("Math.imul") && js.contains("__metaInt32"));
    for helper in ["__metaUInt8", "__metaFloat32", "Math.fround", "& 255"] {
        assert!(!js.contains(helper), "{js}");
    }
    let contextual = Project::new(
        r#"@native("nextNumber") func next<T>() -> T
        export func endpoint() -> Float64 { return Float64(1 + next()) }"#,
    );
    let js = contextual.compile("js").unwrap();
    assert!(js.contains("(1 + __metaInt32(nextNumber())) | 0"), "{js}");
}

#[test]
fn javascript_requires_explicit_exports_for_overlapping_runtime_shapes() {
    for source in [
        "export func f(x: Int32) {} export func f(x: Float64) {}",
        "export func f(x: Float32) {} export func f(x: Float64) {}",
        "export func f(x: UInt8) {} export func f(x: Int32) {}",
        "export func f(x: Float32) {} export func f(x: UInt8) {}",
        "export class Foo { init(x: Int32) {} init(x: Float64) {} }",
        "import Collections export func f(x: List<Int32>) {} export func f(x: List<Float32>) {}",
        "import Collections export func f(x: List<Int32>) {} export func f(x: MutableList<Int32>) {}",
        "export interface API { func f(x: String?) func f(x: Int32?) }",
        "export data class Box<T> { let value: T } export func f(x: Box<Int32>) {} export func f(x: Box<String>) {}",
        "export func f(x: (String) -> Bool) {} export func f(x: (Bool) -> Bool) {}",
    ] {
        let p = Project::new(source);
        let error = p.compile("js").unwrap_err();
        assert!(error.contains("@jsName"), "{error}");
        p.compile("swift").unwrap();
    }
    let p = Project::new(
        r#"
        @jsName("other") export func f(x: Float64) {}
        export func f(x: Int32) {}
        export func other() {}
    "#,
    );
    assert!(
        p.compile("js")
            .unwrap_err()
            .contains("duplicate JavaScript export")
    );
}

#[test]
fn overloads_keep_native_bindings_and_initializer_labels() {
    let p = Project::new(
        r#"
        @native("Base") open class Base {
            #if swift
            @native("init(number:)")
            init(value: Int32)
            #elseif js
            init(value: Int32)
            #endif
            #if swift
            @native("init(text:)")
            init(value: String)
            #elseif js
            init(value: String)
            #endif
            @native("readNumber") open func read(value: Int32) -> Int32
            @native("readText") open func read(value: String) -> Int32
        }
        class Derived: Base {
            init(value: String): super(value) {}
            override func read(value: String) -> Int32 { return super.read(value) }
        }
        func demo() -> Int32 { return Derived("x").read(1) + Base(1).read("x") }
    "#,
    );
    let swift = p.compile("swift").unwrap();
    assert!(swift.contains("super.init(text: value)"), "{swift}");
    assert!(swift.contains("Base(number: Int32(1))"), "{swift}");
    let js = p.compile("js").unwrap();
    assert!(js.contains("super.readText(value)"), "{js}");
    assert!(js.contains(".readNumber(1)"), "{js}");
}

#[test]
fn imported_overloads_keep_distinct_bindings_and_bodies() {
    let p = Project::new(
        r#"
        import "Extra.meta"
        @native("number", module: "./host.mjs")
        func read(value: Int32) -> Int32
        func add(value: Int32) -> Int32 { return read(value) + 5 }
        export func run() -> Int32 { return add(1) + add("s") }
    "#,
    );
    p.file(
        "Extra.meta",
        r#"
        @native("text", module: "./host.mjs")
        func read(value: String) -> Int32
        func add(value: String) -> Int32 { return read(value) + 7 }
    "#,
    );
    let js = p.compile("js").unwrap();
    for name in ["number", "text"] {
        let prefix = format!("import {{ {name} as ");
        let alias = js
            .split_once(&prefix)
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap();
        assert_eq!(js.matches(&format!("{alias}(value)")).count(), 1, "{js}");
    }
}

#[test]
fn private_numeric_templates_specialize_for_each_result_width() {
    let p = Project::new(
        "func square<T: Numeric>(v: T) -> T { return v * v }
         func twice<T: Numeric>(v: T) -> T { return square(v) + square(v) }
         export func runI(x: Int32) -> Int32 { return twice(x) }
         export func runF(x: Float32) -> Float32 { return twice(x) }",
    );
    let js = p.compile("js").unwrap();
    // Two calls with identical type evidence share their specialization.
    assert_eq!(js.matches("Math.imul(v, v)").count(), 1, "{js}");
    assert_eq!(js.matches("Math.fround(v * v)").count(), 1, "{js}");
    assert!(!js.contains("function square(") && !js.contains("function twice("));
    let swift = p.compile("swift").unwrap();
    assert!(swift.contains("v &* v"), "{swift}");
    assert!(swift.contains("v * v"), "{swift}");
}

#[test]
fn javascript_rejects_width_dependent_exports_including_indirect_dependencies() {
    for source in [
        "export func square<T: Numeric>(v: T) -> T { return v * v }",
        "func square<T: Numeric>(v: T) -> T { return v * v }
         export func wrapper<T: Numeric>(v: T) -> T { return square(v) }",
    ] {
        let p = Project::new(source);
        let error = p.compile("js").unwrap_err();
        assert!(error.contains("concrete type evidence"), "{error}");
        p.compile("swift").unwrap();
    }
    let p = Project::new(
        "export func pass<T: Numeric>(v: T) -> T { return v }
         export func same<T: Equatable>(a: T, b: T) -> Bool { return a == b }
         export func before<T: Comparable>(a: T, b: T) -> Bool { return a < b }",
    );
    for target in ["js", "swift"] {
        p.compile(target).unwrap();
    }
}

#[test]
fn scalar_programs_do_not_require_the_prelude_or_unrelated_runtime_helpers() {
    for backend in metac::backends() {
        for source in [
            "export func square(x: Int32) -> Int32 { return x * x }",
            "export func hello(name: String) -> String { return \"Hello \" + name }",
        ] {
            let p = Project::new(source);
            let files = metac::compile_with_options(
                &p.0.join("Test.meta"),
                "Test",
                backend.as_ref(),
                metac::Options {
                    no_prelude: true,
                    ..Default::default()
                },
            )
            .unwrap();
            for output in files {
                let code = output.contents;
                for unexpected in [
                    "class MutableList",
                    "ListIterator",
                    "MapEntry",
                    "enum Result",
                    "scalarCount",
                    "StringIndex",
                ] {
                    assert!(!code.contains(unexpected), "{code}");
                }
                if source.contains("square") {
                    assert!(!code.contains("__metaText"), "{code}");
                }
            }
        }
    }
}

#[test]
fn swift_uses_arrays_for_private_storage_and_preserves_public_references() {
    let p = Project::new(
        r#"
        import Collections
        func update(xs: MutableList<Int32>) { xs[0] += xs[1] }
        export func edit(shared: MutableList<Int32>) -> List<Int32> {
            let temp = mutableListOf(1, 2)
            update(temp)
            update(shared)
            let copy = temp.toList().toMutableList()
            copy.add(shared[0])
            return copy.toList()
        }
        "#,
    );
    let swift = p.compile("swift").unwrap();
    for fragment in [
        "func update(_ xs: inout [Int32])",
        "public func edit(_ shared: MutableList<Int32>)",
        "var temp: [Int32] = [",
        "update(&temp)",
        "update(&shared.items)",
        "var copy: [Int32] = temp",
        "copy.append(shared.get(",
    ] {
        assert!(swift.contains(fragment), "{fragment}\n{swift}");
    }
}

#[test]
fn swift_keeps_wrappers_for_escaping_lists_and_reentrant_calls() {
    let p = Project::new(
        r#"
        import Collections
        func escape() -> MutableList<Int32> {
            let result = mutableListOf(1)
            return result
        }
        func capture() -> () -> Int32 {
            let values = mutableListOf(1)
            return { values[0] }
        }
        func alias(a: MutableList<Int32>, b: MutableList<Int32>) { a.add(b.size) }
        func write(items: MutableList<Int32>) { items.add(1) }
        func callback(items: MutableList<Int32>, run: () -> Int32) { items.add(run()) }
        func copyAt(src: MutableList<Int32>, dest: MutableList<UInt8>, i: Int32) {
            dest.add(UInt8(src[i]))
        }
        func lateArgument(src: MutableList<Int32>, dest: MutableList<UInt8>) {
            copyAt(src, dest, src.removeAt(0))
        }
        func demo() {
            let x = mutableListOf(2)
            let y = x
            let op = write
            op(y)
            alias(x, y)
            callback(x) { y[0] }
        }
        class Owner {
            let storage: MutableList<Int32>
            init(storage: MutableList<Int32>) { this.storage = storage }
            private func read() -> Int32 { return this.storage.size }
            private func modify(xs: MutableList<Int32>) { xs.add(this.read()) }
            func run() {
                let local = this.storage
                this.modify(local)
            }
        }
        "#,
    );
    let swift = p.compile("swift").unwrap();
    assert!(!swift.contains("inout [Int32]"), "{swift}");
    assert!(!swift.contains("inout [UInt8]"), "{swift}");
    for name in ["result", "values", "x"] {
        assert!(
            swift.contains(&format!("let {name}: MutableList<Int32>")),
            "{swift}"
        );
    }
}

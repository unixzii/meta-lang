//! Measure compilation, including loading and dropping the result. Keep fixture
//! construction, Cargo, native host compilers and output checks outside timing.
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            eprintln!("cannot clean benchmark directory: {error}");
        }
    }
}

#[derive(Clone, Copy)]
enum Case {
    Control,
    Generic,
    Direct,
    Operator,
}

fn project(case: Case) -> Project {
    let numbers = "x: Int32, y: Int32";
    let document = "doc: Doc, i: Int32";
    let pair = "struct Pair<T> { let first: T let second: T }\ninline func pick<T>(p: Pair<T>) -> T { return p.first }\n";
    let bindings = r#"@native("HostDoc")
external class Doc {
    @operator("[]") func field(key: String) -> Doc
    @operator("[]") func at(i: Int32) -> Doc
    @operator("[]=") func text(key: String, value: String)
    @operator("[]=") func count(key: String, value: Int32)
    @operator("[]=") func replace(i: Int32, value: Doc)
    @operator("+") func plus(n: Int32) -> Int32
    @operator("+") func merge(other: Doc) -> Doc
}
"#;
    let (params, declarations, body) = match case {
        Case::Control => (
            numbers,
            "",
            "let a = x + y
    var b = a * 2
    if b > 100 { b = b - a }
    return b",
        ),
        Case::Generic => (
            numbers,
            pair,
            "let pair = Pair(first: x, second: y)
    let nested = Pair(first: pair, second: pair)
    let result = pick(nested)
    return result.first + result.second",
        ),
        Case::Direct => (
            document,
            bindings,
            r#"let child = doc.field("items").at(i)
    child.count("count", i)
    return child.plus(i)"#,
        ),
        Case::Operator => (
            document,
            bindings,
            r#"let child = doc["items"][i]
    child["count"] = i
    return child + i"#,
        ),
    };

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!("meta-bench-{}-{nonce}", std::process::id()));
    fs::create_dir(&path).unwrap();
    let project = Project(path);
    let mut entry = String::new();
    for file in 0..100 {
        writeln!(entry, "import \"Part{file}.meta\"").unwrap();
        let mut source = String::new();
        for i in file * 100..(file + 1) * 100 {
            writeln!(source, "func calc{i}({params}) -> Int32 {{\n    {body}\n}}").unwrap();
        }
        fs::write(project.0.join(format!("Part{file}.meta")), source).unwrap();
    }
    entry.push_str(declarations);
    fs::write(project.0.join("Main.meta"), entry).unwrap();
    project
}

fn measure(path: &Path, backend: &dyn meta_backend::Backend, case: &str) -> u64 {
    let compile = || metac::compile(path, "Bench", backend).unwrap();
    // Stable across processes and toolchains. A change in output deserves review.
    let fingerprint = compile()
        .iter()
        .flat_map(|o| o.contents.bytes())
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    let mut samples = [0.0; 9];
    for sample in &mut samples {
        let start = Instant::now();
        drop(std::hint::black_box(compile()));
        *sample = start.elapsed().as_secs_f64() * 1000.0;
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "{case:8} {:5} median {:8.2} ms  min {:8.2} ms  output {fingerprint:016x}",
        backend.name(),
        samples[4],
        samples[0]
    );
    fingerprint
}

fn main() {
    use meta_ir as ir;
    use meta_syntax::{Span, ast};
    use std::mem::size_of;
    println!(
        "Bytes: Span {} Ident {} AST Expr {} Stmt {} TyId {} IR Expr {} Stmt {}",
        size_of::<Span>(),
        size_of::<ast::Ident>(),
        size_of::<ast::Expr>(),
        size_of::<ast::Stmt>(),
        size_of::<ir::TyId>(),
        size_of::<ir::Expr>(),
        size_of::<ir::Stmt>()
    );

    let mut direct = std::collections::BTreeMap::new();
    for (name, case) in [
        ("control", Case::Control),
        ("generic", Case::Generic),
        ("direct", Case::Direct),
        ("operator", Case::Operator),
    ] {
        let project = project(case);
        for backend in metac::backends() {
            let fingerprint = measure(&project.0.join("Main.meta"), backend.as_ref(), name);
            match case {
                Case::Direct => {
                    direct.insert(backend.name().to_owned(), fingerprint);
                }
                Case::Operator => assert_eq!(fingerprint, direct[backend.name()]),
                _ => {}
            }
        }
    }
}

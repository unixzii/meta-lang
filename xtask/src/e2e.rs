use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{Result, cargo, execute, reference};

const CASES: &[(&str, &str)] = &[
    ("Async", "async 42 31 43 8"),
    ("Enums", "enums 42 7 1"),
    ("Numbers", "numbers 255 0"),
    ("Parity", "parity 1 11"),
    ("Overloads", "overloads 70"),
    ("Operators", "operators 42 30 12342"),
    ("Cells", "cells 42 9"),
    ("Interfaces", "interfaces 995"),
    ("Values", "values 5 7"),
    ("Collections", "collections 32 9"),
    ("JSONDocument", "json 2"),
    ("Geometry", "geometry -60"),
    ("SIMD", "simd 1240 1040400"),
    ("Closures", "closures 140 12"),
    ("View", "view 7,100,84,5,1,9,9"),
    ("Semantics", ""),
];

pub struct Options {
    js: bool,
    swift: bool,
    optimized: bool,
    tsc: Option<PathBuf>,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let mut options = Self {
            js: true,
            swift: true,
            optimized: false,
            tsc: None,
        };
        let mut require_tsc = false;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--target" => match args.next().as_deref() {
                    Some("js") => {
                        options.swift = false;
                        options.js = true;
                    }
                    Some("swift") => {
                        options.swift = true;
                        options.js = false;
                    }
                    _ => return Err("--target requires js or swift".into()),
                },
                "--tsc" => options.tsc = Some(args.next().ok_or("missing --tsc path")?.into()),
                "--require-tsc" => require_tsc = true,
                "--optimized" => options.optimized = true,
                _ => return Err(format!("unknown option '{arg}'").into()),
            }
        }
        if options.js && options.tsc.is_none() {
            if Command::new("tsc")
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                options.tsc = Some("tsc".into());
            } else if require_tsc {
                return Err("TypeScript is required, pass --tsc or put tsc on PATH".into());
            } else {
                println!("TypeScript check skipped (pass --tsc to enable)");
            }
        }
        Ok(options)
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = env::temp_dir().join(format!("metac-{}-{nonce}", process::id()));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(err) = fs::remove_dir_all(&self.0) {
            eprintln!("could not clean {}: {err}", self.0.display());
        }
    }
}

pub fn run(options: Options) -> Result<()> {
    cargo(&["build", "--locked", "-p", "metac"])?;
    let compiler = env::current_exe()?.with_file_name(format!("metac{}", env::consts::EXE_SUFFIX));
    let scratch = Scratch::new()?;
    for &(name, expected) in CASES {
        let input = format!("tests/fixtures/{name}.meta");
        let out = scratch.0.join(name);
        let (args, expected) = if name == "Semantics" {
            reference::integers()
        } else {
            (Vec::new(), expected.to_owned())
        };
        for target in ["js", "swift"] {
            if (target == "js" && !options.js) || (target == "swift" && !options.swift) {
                continue;
            }
            let result = (|| -> Result<String> {
                execute(
                    Command::new(&compiler)
                        .arg(&input)
                        .args(["--target", target, "--output"])
                        .arg(&out),
                )?;
                if name == "Geometry" {
                    check_geometry(&out, target)?;
                }
                if target == "js" {
                    js(&out, name, &args, options.tsc.as_deref())
                } else {
                    swift(&out, name, &args, options.optimized)
                }
            })()
            .map_err(|e| format!("{target} / {name}: {e}"))?;
            if result != expected {
                let line = result
                    .lines()
                    .zip(expected.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(result.lines().count().min(expected.lines().count()));
                return Err(format!(
                    "{target} / {name} mismatch at line {} for {:?}: expected {:?}, got {:?}",
                    line + 1,
                    args.get(line),
                    expected.lines().nth(line),
                    result.lines().nth(line)
                )
                .into());
            }
            println!("{target} / {name} passed");
            if name == "Parity" {
                let out = out.join("fallback");
                execute(
                    Command::new(&compiler)
                        .arg(&input)
                        .args(["--target", target, "--use-fallbacks", "--output"])
                        .arg(&out),
                )?;
                let fallback = if target == "js" {
                    js(&out, name, &args, options.tsc.as_deref())?
                } else {
                    swift(&out, name, &args, options.optimized)?
                };
                if fallback != result {
                    return Err(format!("{target} / {name} fallback mismatch").into());
                }
                println!("{target} / {name} fallbacks passed");
            }
        }
    }
    Ok(())
}

fn check_geometry(out: &Path, target: &str) -> Result<()> {
    let ext = if target == "js" { "mjs" } else { "swift" };
    let text = fs::read_to_string(out.join(format!("Geometry.{ext}")))?;
    for helper in [
        "translatedPoint",
        "scaledSize",
        "signedSizeArea",
        "rectFrom",
        "rectOrigin",
        "rectSize",
        "rectCenter",
        "signedArea",
        "translated",
    ] {
        if text.contains(&format!("{helper}(")) {
            return Err(format!("{helper} was not inlined").into());
        }
    }
    if target == "swift" {
        for ty in ["Point", "Size", "Rect"] {
            if text.contains(&format!("struct {ty}")) || !text.contains(&format!("CG{ty}")) {
                return Err(format!("expected native CG{ty} representation").into());
            }
        }
        if !text.contains("size.width") {
            return Err("expected stored rectangle width".into());
        }
    }
    Ok(())
}

fn host_module(name: &str) -> Option<&'static str> {
    match name {
        "View" | "Closures" => Some("Host"),
        "Async" => Some("AsyncHost"),
        _ => None,
    }
}

fn js(out: &Path, name: &str, args: &[String], tsc: Option<&Path>) -> Result<String> {
    let hosts = Path::new("tests/hosts");
    // Plain .d.ts consumers require an ESM package for native ESM imports.
    fs::write(out.join("package.json"), r#"{"type":"module"}"#)?;
    if let Some(module) = host_module(name) {
        for ext in ["mjs", "d.mts"] {
            let dep = format!("{module}.{ext}");
            fs::copy(hosts.join(&dep), out.join(&dep))?;
        }
    }
    let host = out.join(format!("Test{name}.mjs"));
    fs::copy(hosts.join(format!("{name}.mjs")), &host)?;
    if let Some(tsc) = tsc {
        let mut check = Command::new(tsc);
        check.args(["--noEmit", "--strict", "--module", "nodenext"]);
        for ext in ["d.mts", "d.ts"] {
            check.arg(out.join(format!("{name}.{ext}")));
        }
        let fixture = hosts.join(format!("{name}.mts"));
        if fixture.exists() {
            let path = out.join(format!("Test{name}.mts"));
            fs::copy(fixture, &path)?;
            check.arg(path);
        }
        execute(&mut check)?;
    }
    execute(Command::new("node").arg(host).args(args))
}

fn swift(out: &Path, name: &str, args: &[String], optimized: bool) -> Result<String> {
    let compiler = || {
        let mut cmd = Command::new("swiftc");
        cmd.args(["-warnings-as-errors", "-module-cache-path"])
            .arg(out.parent().unwrap().join("cache"))
            .arg("-I")
            .arg(out);
        if name == "Async" {
            cmd.args([
                "-swift-version",
                "6",
                "-enable-upcoming-feature",
                "NonisolatedNonsendingByDefault",
            ]);
        }
        if optimized {
            cmd.arg("-O");
        }
        cmd
    };
    let mut objects = Vec::new();
    let mut build = |module: &str, source: &Path| -> Result<()> {
        let obj = out.join(format!("{module}.o"));
        execute(
            compiler()
                .args([
                    "-parse-as-library",
                    "-module-name",
                    module,
                    "-emit-module",
                    "-emit-module-path",
                ])
                .arg(out.join(format!("{module}.swiftmodule")))
                .arg("-emit-object")
                .arg(source)
                .arg("-o")
                .arg(&obj),
        )?;
        objects.push(obj);
        Ok(())
    };
    if let Some(module) = host_module(name) {
        build(
            module,
            &Path::new("tests/hosts").join(format!("{module}.swift")),
        )?;
    }
    let source = out.join(format!("{name}.swift"));
    build(name, &source)?;
    let host = out.join(format!("Test{name}"));
    let mut consumer = compiler();
    if name == "Async" {
        consumer.arg("-parse-as-library");
    }
    execute(
        consumer
            .arg("-module-name")
            .arg(format!("Test{name}"))
            .arg(format!("tests/hosts/{name}.swift"))
            .args(objects)
            .arg("-o")
            .arg(&host),
    )?;
    execute(Command::new(host).args(args))
}

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use meta_backend::Output;

const HELP: &str = "\
Compile Meta source to native source files.

Usage: metac <input.meta> --target <target> [options]

Options:
  -t, --target <target>     Select one registered backend
  -o, --output <directory>  Output directory [default: generated]
      --module <name>       Output stem [default: input stem]
      --no-prelude          Skip the implicit import of Prelude
      --use-fallbacks       Use checked Meta bodies for optional intrinsic operations
      --check               Validate without writing files
      --list-targets        List registered backends
  -V, --version             Print the compiler version
  -h, --help                Print this help";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let backends = metac::backends();
    let mut input = None;
    let mut out = PathBuf::from("generated");
    let mut target = None;
    let mut module = None;
    let mut check = false;
    let mut options = metac::Options::default();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .filter(|v| !v.starts_with('-'))
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("metac {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--list-targets" => {
                for backend in &backends {
                    println!("{}", backend.name());
                }
                return Ok(());
            }
            "--no-prelude" => options.no_prelude = true,
            "--use-fallbacks" => options.use_fallbacks = true,
            "--check" => check = true,
            "-t" | "--target" => target = Some(value()?),
            "-o" | "--output" => out = PathBuf::from(value()?),
            "--module" => module = Some(value()?),
            x if x.starts_with('-') => return Err(format!("unknown option '{x}'")),
            x if input.is_none() => input = Some(PathBuf::from(x)),
            _ => return Err(format!("unexpected argument '{arg}'")),
        }
    }
    let input = input.ok_or_else(|| format!("missing input file\n{HELP}"))?;
    let target = target.ok_or("missing --target")?;
    let backend = backends
        .iter()
        .find(|b| b.name() == target)
        .ok_or_else(|| format!("unknown target '{target}', see --list-targets"))?;
    let name = module
        .as_deref()
        .or_else(|| input.file_stem()?.to_str())
        .ok_or("missing module name")?;
    let outputs = metac::compile_with_options(&input, name, backend.as_ref(), options)?;
    if !check {
        write_files(&out, outputs).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    Ok(())
}

fn write_files(out: &Path, files: Vec<Output>) -> std::io::Result<()> {
    fs::create_dir_all(out)?;
    for file in files {
        let path = out.join(file.name);
        if fs::read(&path).is_ok_and(|existing| existing == file.contents.as_bytes()) {
            continue;
        }
        let tmp = path.with_file_name(format!(
            ".{}.{}.tmp",
            path.file_name().unwrap().to_string_lossy(),
            std::process::id()
        ));
        fs::write(&tmp, file.contents)?;
        fs::rename(tmp, path)?;
    }
    Ok(())
}

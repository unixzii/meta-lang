//! Repository maintenance commands. Keep this crate independent of the compiler
//! so end-to-end tests use the same executable and files as downstream projects.
mod e2e;
mod reference;

use std::env;
use std::path::Path;
use std::process::{Command, ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = "\
Usage: cargo xtask <task> [options]

Tasks:
  bench     Benchmark release compilation of multi-file projects
  check     Check formatting, lint the workspace and run Rust tests
  e2e       Compile and exercise generated modules from native hosts
  test      Run check and e2e

Options for e2e and test:
  --target <js|swift>  Run a single backend (default: both)
  --tsc <path>         Check declarations with this TypeScript compiler
  --require-tsc        Fail if no TypeScript compiler is available
  --optimized          Build Swift modules and consumers with -O";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("bench") if args.len() == 0 => {
            cargo(&["bench", "--locked", "-p", "metac", "--bench", "compile"])
        }
        Some("check") if args.len() == 0 => check(),
        Some("test") => {
            let options = e2e::Options::parse(args)?;
            check()?;
            e2e::run(options)
        }
        Some("e2e") => e2e::run(e2e::Options::parse(args)?),
        None | Some("-h" | "--help") => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}

fn check() -> Result<()> {
    cargo(&["fmt", "--all", "--", "--check"])?;
    cargo(&[
        "clippy",
        "--locked",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", "--locked", "--workspace"])
}

fn cargo(args: &[&str]) -> Result<()> {
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(args);
    if !cmd.status()?.success() {
        return Err(format!("cargo {} failed", args[0]).into());
    }
    Ok(())
}

fn execute(cmd: &mut Command) -> Result<String> {
    let output = cmd
        .output()
        .map_err(|e| format!("cannot run {:?}: {e}", cmd.get_program()))?;
    if !output.status.success() {
        return Err(format!(
            "{:?} exited with {}\n{}{}",
            cmd.get_program(),
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?
        .replace("\r\n", "\n")
        .trim_end()
        .to_owned())
}

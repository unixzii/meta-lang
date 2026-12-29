# Contributing to Meta

Please read the [project license](LICENSE) before contributing. Use English for
code, comments, diagnostics, fixtures, and documentation. Prefer small changes
with a regression test that explains the observable behavior.

## Environment

- Rust 1.88 or newer with rustfmt and Clippy.
- Node.js 22 or newer and TypeScript for the JavaScript host suite.
- Swift 6.2 or newer on macOS with CoreGraphics for the complete Swift suite.
  The async fixture enables strict Swift 6 checking and
  `NonisolatedNonsendingByDefault` for all three modules.

The compiler and the repository tools are Rust workspace members. Use Cargo
from the repository root. Keep Cargo.lock in sync with workspace metadata.

## Development commands

```sh
cargo run -p metac -- tests/fixtures/Cells.meta -t js --check
cargo test -p meta-syntax
cargo test -p meta-sema
cargo test -p metac
cargo xtask check
cargo xtask e2e --target js --require-tsc
cargo xtask e2e --target swift --optimized
cargo xtask test --require-tsc
```

`cargo xtask check` runs rustfmt in check mode, Clippy with warnings denied,
and all workspace tests. Format only code you change. Use `--tsc /path/to/tsc`
if TypeScript is installed outside PATH. Without `--require-tsc` the runner
reports a skipped declaration check when the compiler is unavailable.

## Making changes

1. For a syntax change, add parser tests, including invalid input and original
   source positions. Update the keyword table instead of comparing keyword
   strings throughout the compiler.
2. For a semantic change, test the typed result or diagnostic. Include a case
   with user-defined types when adding a language convention.
3. For a backend change, add a native consumer in `tests/hosts/`. Verify the
   public API from a separate module. Avoid assertions that rely only on
   generated source formatting.
4. Keep `stdlib/` exclusively for Meta source. Register native implementations
   in `backends/<backend>/src/stdlib/mod.rs` alongside their host sources.
   Put compiler helpers in `backends/<backend>/src/runtime/`. Build output
   belongs in an ignored directory.
5. Document any change to public behavior and check both supported targets.
   Do not commit build products or generated declarations.

The [architecture guide](docs/architecture.md) documents how to register a
backend. For a new feature, include the equivalent Meta source and the expected
observable behavior in the review description.

## Compiler benchmarks

Run `cargo xtask bench` on an idle machine. Each case uses 100 imported files
with 10,000 functions. The harness reports the median and minimum of nine
warm release compilations per backend, including loading and teardown. It
excludes input generation, output writes, and host compilation. Compare the
output fingerprints as well as the timings. Keep the machine, toolchain, and
workloads fixed when comparing revisions.

The `direct` and `operator` cases use the same document bindings. Each function
reads two nested subscripts, writes a field and adds an integer. The harness
checks that operator syntax produces the same output fingerprint as calling
the selected methods by name on each backend.

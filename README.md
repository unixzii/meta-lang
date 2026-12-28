# Meta

Meta is a statically typed language that compiles to any other language source.
You can write APIs that can be consumed directly from the host project. The
compiler only produces source files and has no runtime process.

**Status:** experimental. The compiler and standard library are developed together.
Source syntax, the command line, and the generated API may change.

```meta
export struct Size {
    let width: Int32
    let height: Int32
}

export func inset(size: Size, padding: Int32) -> Size {
    let p = max(0, padding)
    let w = max(0, size.width)
    let h = max(0, size.height)
    return Size(
        width: w - 2 * min(p, w / 2),
        height: h - 2 * min(p, h / 2)
    )
}
```

## Quick start

Build with Rust 1.88 or newer. The workspace has no third-party Rust dependencies.
The standalone executable embeds its standard library and host support files.

```sh
cargo build --release --locked
target/release/metac --list-targets
target/release/metac tests/fixtures/Algorithms.meta --target js --output generated
target/release/metac tests/fixtures/Algorithms.meta --target swift --output generated
```

The JavaScript backend writes an ES module and TypeScript declarations.
Try it with Node.js 22 or newer.

```sh
node --input-type=module <<'JS'
import { Size, inset } from "./generated/Algorithms.mjs";
const result = inset(new Size(101, 80), 60);
console.log(result.width, result.height); // 1 0
JS
```

Add `generated/Algorithms.swift` to a Swift target. For a standalone smoke test,
use a directory that does not already contain a file named `main.swift`.

```sh
mkdir -p generated/demo
cat > generated/demo/main.swift <<'SWIFT'
let result = inset(Size(width: 101, height: 80), 60)
print(result.width, result.height) // 1 0
SWIFT
swiftc generated/Algorithms.swift generated/demo/main.swift -o generated/demo/example
generated/demo/example
```

Use `--check` for validation without writing output, `--module Name` to override
the file stem, and `--help` for all options. The compiler imports
[Prelude](stdlib/Prelude.meta) automatically. Use `--no-prelude` for a
standalone compilation without that implicit import. Compile each target separately.
Host symbols are resolved by the host toolchain.

## Project guide

- [A tour of Meta](docs/language-tour.md) walks you through drawing a route
  on a grid and running the same program from JavaScript and Swift.
- [Enums and patterns](docs/language-tour.md#match-associated-values) covers
  generic cases, `Result`, guards and switch expressions.
- [JSON documents](docs/json.md) shows how to read, build and encode JSON.
- [SIMD vectors](docs/simd.md) covers vector arithmetic, scaling and dot products.
- [Async functions and tasks](docs/language-tour.md#wait-for-two-routes) shows how
  to start work and await its result. Swift async output requires Swift 6.2+
  and [caller isolation support](docs/bindings.md#async-bindings).
- [Function overloading](docs/language-tour.md#function-overloading) covers
  functions, methods, interface requirements and initializers.
- [Operator overloading](docs/language-tour.md#operator-overloading) shows how
  to dispatch subscript reads, writes and arithmetic by operand type.
- [Native bindings](docs/bindings.md) describes `#if`, `@native`, and construction.
- [Compiler architecture](docs/architecture.md) explains the frontend, typed IR,
  standard library, and backend extension points.
- [Contributing](CONTRIBUTING.md) describes formatting, CI, and the test harness.

```sh
cargo xtask check
cargo xtask e2e --target js
cargo xtask e2e --target swift
```

Run `cargo xtask test --require-tsc` on macOS with Swift, Node.js, and TypeScript
on PATH to run the complete suite. The test runner compiles the
[Meta fixtures](tests/fixtures/) and runs their [JavaScript and Swift hosts](tests/hosts/)
against expected results. The Swift geometry test requires CoreGraphics.

## License

Meta uses the [MIT + No Capture License, version 1.1](LICENSE)
(`LicenseRef-MITNC-1.1`). This is a source-available license with restrictions
on certain parties and uses. It is not OSI-approved. Read the full license
before using or redistributing this project, including any runtime source
incorporated in generated files. The [upstream text](https://github.com/the-shop/mitnc/blob/v1.1/LICENSE)
is used with the project copyright notice.

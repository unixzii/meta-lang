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
target/release/metac examples/Algorithms.meta --target js --output generated
target/release/metac examples/Algorithms.meta --target swift --output generated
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
the file stem, and `--help` for all options. Compile each target separately.
Host symbols are resolved by the host toolchain.

## Examples

| Source | What to look for |
| --- | --- |
| [Algorithms](examples/Algorithms.meta) | Value semantics, public constructors, integer arithmetic, Unicode |
| [Cells](examples/Cells.meta) | User-defined generic interfaces, refinement, and a shared object |
| [Collections](examples/Collections.meta) | Read-only aliases, snapshots, iteration, insertion order |
| [Geometry](examples/Geometry.meta) | A Meta helper inlined into a native Swift `CGRect` operation |
| [View](examples/View.meta) | A host subclass, renamed overrides, and an explicit `super` call |

The view example depends on a host module. [Swift](tests/hosts/Host.swift) and
[JavaScript](tests/hosts/Host.mjs) test hosts demonstrate the expected contract.
The Swift geometry binding requires CoreGraphics.

## Project guide

- [Language guide](docs/language.md) covers the implemented subset and its limits.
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
on PATH to run the complete suite. The hosts compile independently from the
generated module. The test runner checks both against expected results.

## License

Meta uses the [MIT + No Capture License, version 1.1](LICENSE)
(`LicenseRef-MITNC-1.1`). This is a source-available license with restrictions
on certain parties and uses. It is not OSI-approved. Read the full license
before using or redistributing this project, including any runtime source
incorporated in generated files. The [upstream text](https://github.com/the-shop/mitnc/blob/v1.1/LICENSE)
is used with the project copyright notice.

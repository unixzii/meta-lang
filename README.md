# Meta

Meta is a statically typed language that compiles to any other language
source. Import the generated module directly from the host project. The
compiler embeds its standard library and emits the host helpers it needs.

> ⚠️ This is an **experimental** project.
>
> The compiler and standard library are developed together.
Source syntax, the command line, and the generated API may change.

```meta
export data class Cart {
    let subtotalCents: Int32
    let shippingCents: Int32
}

export enum Coupon {
    case none
    case percentOff(Int32)
    case fixedOff(Int32)
}

func discountFor(subtotal: Int32, coupon: Coupon) -> Int32 {
    switch coupon {
        case .none:
            return 0
        case .percentOff(rate):
            return subtotal * rate / 100
        case .fixedOff(amount):
            return amount
    }
}

export func finalTotal(cart: Cart, coupon: Coupon) -> Int32 {
    let net = cart.subtotalCents - discountFor(cart.subtotalCents, coupon)
    if net <= 0 { return 0 }
    if net >= 5000 { return net }
    return net + cart.shippingCents
}
```

## Quick start

Build with Rust 1.88 or newer. The standalone executable embeds its standard library
and host support files.

```sh
# Build the compiler
cargo build --release --locked

# Check supported targets
target/release/metac --list-targets

# Compile your program to JavaScript
target/release/metac path/to/YourProgram.meta --target js
```

Use `--check` for validation without writing output, `--module Name` to override
the file stem, and `--help` for all options. The compiler imports
[Prelude](stdlib/Prelude.meta) automatically. Use `--no-prelude` for a
compilation with only [Core](stdlib/Core.meta) and your explicit imports. Compile
each target separately. Host symbols are resolved by the host toolchain.

[A tour of Meta](docs/language-tour.md) walks you through drawing a route on a grid
and running the same program from JavaScript and Swift.

## Contributing to Meta

- [Compiler architecture](docs/architecture.md) explains the frontend, typed IR,
  standard library, and backend extension points.
- [JSON documents](docs/json.md) shows how to read, build and encode JSON.
- [SIMD vectors](docs/simd.md) covers vector arithmetic, scaling and dot products.
- [Native bindings](docs/bindings.md) describes `#if`, `@native`, and construction.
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

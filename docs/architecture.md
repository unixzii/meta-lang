# Compiler architecture

The workspace is organized around a one-way dependency from the driver to the
front end and the registered backends. The driver runs one target per invocation.

```text
entry file + imports
    |
    v
meta-syntax    conditional selection, lexer, recursive descent, Pratt parser
    |
    v
meta-sema      declaration collection, interface checks, typed body checking
    |
    v
meta-ir        resolved calls, explicit conversions, hygienic inline expansion
    |
    v
meta-backend   shared source writer and binding validation helpers
    |
    +--- meta-javascript    ES module and declarations
    +--- meta-swift         Swift source
```

## Front end

Source locations are half-open UTF-8 byte spans in a source table. Diagnostics
use the original file, including lines skipped by conditional selection.
The token table in [lexer.rs](../crates/meta-syntax/src/lexer.rs) owns keyword
spellings. The parser uses token kinds. For example, the internal identity of
an initializer is independent of the source token.

The loader resolves relative source imports against the importing file and
deduplicates canonical paths. Standard module names select embedded Meta
source. All imports currently contribute to one compilation unit. Signatures
are collected before bodies, so source order does not restrict references.

The semantic pass checks value layout, member visibility, interface cycles,
conformance, native inheritance, and export boundaries. Type parameters are
invariant. Interface traversal substitutes arguments at every inheritance edge.
Calls carry the declaring type, not just the receiver's static type. This
allows a native override and a `super` call to share one binding.

Subscripts use ordinary `get` and `set` lookup. Iteration resolves `iterator`,
`hasNext`, and `next`, then creates a local iterator and a `while` loop. The
front end has no knowledge of collection type names, factories, or methods
beyond these general language conventions.

## Typed IR and expansion

The IR preserves structured control flow, methods and value types. An
explicit coercion records each allowed upcast or optional injection. Inlining
runs after type checking. It substitutes typed arguments and type variables
and introduces compiler-reserved temporaries for nontrivial argument
expressions. A scoped expression keeps temporaries inside a short-circuit
operand. Inline cycles and excessive expansion are diagnostics.

The compiler generates all outputs in memory before the driver writes them.
Ordered maps and sets keep declaration and import order stable. The CLI
leaves identical files alone, and replaces each changed file via a sibling
temporary file.

## Library boundary

`stdlib/` contains only Meta source. A build check rejects other non-hidden files.
[Collections.meta](../stdlib/Collections.meta) defines interfaces, generic
implementations, mutation tracking, iteration, and ordered map operations.
[Geometry.meta](../stdlib/Geometry.meta) demonstrates target-specific type
representation and shared algorithms. No generated host source is checked in.

`runtime/<backend>/` contains hand-written primitives needed by individual
libraries. The build embeds them separately from Meta source. An output
selects a runtime directory and extension. Importing `Collections` adds only
the corresponding support file to that output. For example, both JavaScript
declaration variants share one declaration companion. Low-level helpers for
core language operations such as wrapping division live with each backend.

For a new standard module, add `stdlib/Name.meta`. If its external declarations
need support code, add matching `runtime/<backend>/Name.<extension>` files
and a host fixture. Avoid extending the compiler for a library API.

## Adding a backend

1. Create a workspace crate under `backends/`. Depend on `meta-backend`,
   `meta-ir` and `meta-syntax`.
2. Implement `Backend::name` and `Backend::generate`. The name becomes the
   conditional compilation selector. Validate native annotations in that
   backend and return named output files in memory.
3. Add the crate dependency to `metac` and register it in `metac::backends`.
   Keep target selection out of the parser, type system and inline expander.
4. Define the target bindings and runtime companions for supported library
   modules. Add host tests to `xtask`, including negative cases.
5. Run the same semantic fixtures against existing targets. If an operation
   cannot be represented correctly, reject it with a source diagnostic.

The backend interface is a Rust source API and is not a stable binary plugin
ABI. The compiler integration tests include a synthetic backend that supplies
its own selector without changing the front end.

## Verification

`cargo xtask check` runs Rust formatting, lint and diagnostic tests. The
`e2e` task executes the real CLI in an isolated directory, compiles native
consumers, and compares their outputs with independently specified expected
values. The arithmetic oracle uses widened Rust integers with one final
truncation. This avoids relying on either generated backend as a reference.
Host tests also assert type-level read-only access in TypeScript, native
callbacks across a Swift module boundary, Unicode key distinctions, and
preserved alias identity.

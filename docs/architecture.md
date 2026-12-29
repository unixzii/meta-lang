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

## Storage and identity

`meta-core` supplies typed indices, dense arenas, symbols and diagnostics.
A compilation unit owns one interner. Tokens point into source bytes and
the lexer stores decoded string literals separately. The parser interns
identifiers across all imports. An identifier contains a symbol and a span.
A source file must fit in 32-bit byte offsets. Diagnostics still compute
columns in Unicode scalars. IDs are local to their owner and never serialized.

A top-level declaration owns its syntax tree, including nested methods.
An arena can store individual nodes or contiguous lists. A list is committed
after its children so nested calls never interleave their arguments. Once
signatures are known, checking consumes declarations one at a time. Discard
the declaration's arenas immediately after lowering its bodies.

A symbol identifies a spelling. Function tables group declarations by name.
A function ID records its declaring scope, spelling and index within the
group. The index identifies the declaration throughout checking, inlining,
isolation analysis and emission. It never affects ranking. A type parameter
is identified by its owner, method if present, overload index and symbol. The type context
interns structural keys, including nested arguments, and substitutions map
canonical type IDs to type IDs. Type
arguments of arity zero through two fit inline. Longer lists share storage.
Use `Module::kind` to inspect a type and `Module::describe` in diagnostics.

Every function has an expression pool. Each initializer owns a separate
plan for field values and the selected super initializer. The inline pass
traverses only bodies with inline calls. It remaps template and caller IDs into a new pool before
replacing the old one. Mutable statement blocks retain ordinary vectors.
Ordered declaration maps and retained public names make emission independent
of interning order. Swift caches type spellings only outside protocol alias
scopes.

Run `cargo xtask bench` to measure wall time, node sizes and output
fingerprints. See [Contributing](../CONTRIBUTING.md) for workload details.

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
invariant. Both structs and classes can satisfy interface requirements.
Interfaces constrain type parameters and declare conformances. A value
keeps its concrete type throughout a call. Resolving a member through a
bound records the declaration that supplied the requirement. The backend
can select the corresponding implementation without packaging the value
in an interface container.

Each method gets its own type parameters in addition to those of its
owner. A projection such as `S.Cursor` remains symbolic while checking
a generic body. The type context substitutes the original receiver for
the declaring interface when resolving a projection, including one
inherited from a parent. Concrete arguments resolve their associated
types through the aliases registered on the implementing type. A bound
like `C: Iterable<T>` can also infer `T` from the conformance of `C`.

Representation capabilities are separate from interface bounds.
`@requires(K, mapKey)` constrains a type parameter or an interface's own
associated type. While resolving signatures, the checker records an edge
from each formal parameter to the type supplied for it. A conformance
also links each associated requirement to its implementing alias.
[Capability inference](../crates/meta-sema/src/capabilities.rs) follows
these edges until no new requirements arise. Parameter identities keep
unrelated declarations and overloads separate. The checker retains the
inference path for diagnostics.

A projection such as `S.Key` uses the requirement declared or inferred
on the interface's `Key`. Using that projection in another declaration
cannot strengthen the original interface. Function bodies check local
annotations, inferred calls and explicit specializations against the
completed signatures. A body that needs an additional capability must
declare it on the parameter's owner.

Functions, methods, initializers and operators share a conversion ranking
pass. It filters by arity, labels and visibility, infers substitutions and
compares applicable signatures one argument at a time. Overload selection
records a single target. A function reference uses its expected signature.
The JavaScript backend builds dispatchers for distinguishable host overloads
and keeps separate internal implementations for statically resolved calls.
Swift uses a private implementation for generic overloads so explicit type
arguments survive Swift's own overload selection.

After checking conformance, the front end builds each type's operator table
from explicit `@operator` methods, specialized interface requirements and the
native base. Entries retain the declaring receiver and method identity.
The checker finds accessible candidates by operator and arity, substitutes
receiver type arguments and compares conversions for each operand. Subscript
assignment considers the key and value together. A tie is a diagnostic.

The checker reuses independently inferred operands. Contextual trials use
expression pool checkpoints so discarded calls and patterns cannot affect
inlining or Swift isolation analysis. The backends receive the selected
method call. A writable subscript target also identifies its paired setter.

Iteration resolves `iterator`, `hasNext` and `next`, then creates a local
iterator and a `while` loop. The checker makes the local mutable when
advancing or testing the iterator requires write access. The front end
has no knowledge of collection type names or factories. A native struct
can store elements indirectly, so its type arguments alone do not imply
a recursive layout. For example, a tree can contain a list of trees.

## Value mutation and writeback

A mutating receiver and an `inout` argument need a writable path. The
checker walks value fields back to a variable or a mutable field on a
class instance. It checks for overlapping writes within a call. Separate
stored fields on a local struct may be borrowed together. A class property
holds one access across all of its value fields. Interface requirements
can share backing storage, so they are checked conservatively. Indexed paths
into the same storage are treated as potentially overlapping even for
different keys.

A subscript read can occur on such a path when its getter and setter
agree on the index and value types. The operator table records the
pair, and the checker verifies access at the call site. Swift emits a
labeled subscript in an extension of the receiving type. The JavaScript
backend plans each access at compile time. It saves the base, index and
getter result in locals, emits the mutation, then calls the setters from
the innermost subscript outward. Only an `inout` argument needs a writable
cell. In short-circuit operands and loop tests, the assignments and calls
stay inside the expression so they run only when the operand is evaluated.
Suspending writes use `try` and `finally` to complete writeback on rejection.
A compound assignment keeps the operation and the location together in the
IR so each index is evaluated once.

Swift uses native value types, `mutating` methods and `inout` arguments.
JavaScript copies mutable records at value boundaries, including explicit
captures and generic arguments. Immutable records can share storage.
Class instances keep their identity. See [Native bindings](bindings.md#value-types-and-inout)
for the host contract.

## Typed IR and expansion

The IR preserves structured control flow, methods and value types. An
explicit coercion records each allowed upcast or optional injection. Inlining
runs after type checking. It substitutes typed arguments and type variables
and introduces compiler-reserved temporaries for nontrivial argument
expressions. A scoped expression keeps temporaries inside a short-circuit
operand. Inline cycles and excessive expansion are diagnostics.

Function types use interned signatures. Checking a closure starts a new
return and loop scope with the enclosing lexical bindings. Its body has a
separate expression pool. Explicit capture initializers belong to the parent
pool and run at creation time. Weak reads and indirect calls are explicit
in the IR. The inline pass remaps capture initializers in the caller and
expands calls inside each closure in its own pool. Mutable local arguments
are evaluated once because callbacks can change them during an inline call.

Async is part of the canonical signature. Every resolved call records
whether it suspends, including indirect calls. The checker requires a
matching explicit `await`. After inline expansion, the Swift emitter checks
lazy operands for suspension, visiting capture initializers but skipping
deferred closure bodies. Conditional expressions and an async fallback
helper keep the right side lazy without using synchronous autoclosures.

[Concurrency.meta](../stdlib/Concurrency.meta) declares the concrete task handle
and launch binding. The JS companion schedules the body once and retains
its promise. Swift separates the native completion task from its result
storage to support actor-local non-Sendable values. Swift binding metadata
seeds a reverse call graph for synchronous actor forwarding. Async calls
already inherit caller isolation and stop this propagation.

The compiler generates all outputs in memory before the driver writes them.
Ordered maps and sets keep declaration and import order stable. The CLI
leaves identical files alone, and replaces each changed file via a sibling
temporary file.

## Enum construction and matching

The declaration pass resolves each case's ordered payload types in the
enum's lexical type parameter scope. Constructor calls reuse generic
specialization and record the case index relative to their result type.
The checker substitutes the same payload types when descending into
patterns. Each function stores typed patterns in its expression pool.
Inline expansion remaps pattern IDs, guards, subjects and branch values.

Statements and expressions share a pattern matrix. An arm is reachable
when its pattern admits a value outside the preceding unguarded rows.
A wildcard query after the last arm provides a missing witness. The
matrix specializes finite domains by constructor and follows the default
rows for open domains. No expression or guard runs during this analysis.

The JavaScript backend evaluates the subject into a temporary, then tests
tags before reading fields. Swift normally uses a native switch. Nested
optionals that require flattening use conditional matching. Both backends
keep guards and branch bodies inside the selected structural match.
Suspending Swift switch expressions use a nonsending helper so a captured
reference remains in the caller's isolation domain.

## Library boundary

The driver imports [Prelude.meta](../stdlib/Prelude.meta) once by default.
Its `Result<T, E>` goes through the same declaration, inference and emission
paths as user enums. The CLI flag `--no-prelude` disables the automatic import.
An explicit `import Prelude` still works.

`stdlib/` contains only Meta source. A build check rejects other non-hidden files.
[Collections.meta](../stdlib/Collections.meta) defines `Iterator<T>`,
`Iterable<T>`, `Collection<T>`, the concrete list iterator and the API of
`List<T>` and `Map<K, V>`. Both backends use native arrays and maps with
copy-on-write storage. Map iteration order is unspecified and key equality
follows the host. Swift emits `Swift.Hashable` constraints for `mapKey`
and stores entries in `[K: V]`. TypeScript uses `string | number | boolean`.
JavaScript keeps its native map. Both backends materialize
a list for `entries` and map iteration. An iterator retains the sequence at
creation, and a copied iterator advances independently.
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
Host tests also assert projected result types in TypeScript, native
callbacks across a Swift module boundary, Unicode key distinctions,
independent value copies, nested writeback and shared class identity.

See the [compiler storage benchmarks](compiler-performance.md) for the
measured node sizes, compilation times, heap usage and methodology.

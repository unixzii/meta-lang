# Compiler architecture

[metac](../crates/metac/src/lib.rs) compiles a graph of Meta files into one
host module per invocation. Both `--check` and normal compilation run the
backend's signature checks. Only the CLI writes files.

| Stage | Input | Output |
| --- | --- | --- |
| [Loader](../crates/metac/src/loader.rs) | Entry file, library imports and target | Source table, syntax module and loaded library names |
| [Syntax](../crates/meta-syntax/src) | Selected source text | Declarations with symbols, spans and local arenas |
| [Analysis](../crates/meta-sema/src/lib.rs) | All declaration headers, then bodies | Canonical types, checked witnesses and typed bodies |
| [IR passes](../crates/meta-ir/src) | Resolved calls and structured control flow | Expanded inline calls and specialized implementations |
| [JavaScript](../backends/javascript/src) | Code generation context | ES module and TypeScript declarations |
| [Swift](../backends/swift/src) | Code generation context | Swift source for a host module |

## Source and library identity

Each filesystem path is canonicalized and loaded once. A named library
import resolves to embedded source. [Core](../stdlib/Core.meta) provides
scalar types, literal defaults and the basic interfaces in every compilation.
[Prelude](../stdlib/Prelude.meta) adds `Result` unless the caller passes
`--no-prelude`. [Collections](../stdlib/Collections.meta) is an explicit
import. The loader records standard module names separately from filesystem
imports. The set includes implicit and transitive imports, with each name
recorded once.

Only the embedded library parser marks declarations as trusted. Copying a
library into an application does not give the file permission to register
intrinsics. A user declaration called `List` has no built-in storage or
operations. When a user interface shadows a Core interface, the library's
references retain the library declaration.

Conditional selection happens in the lexer. Excluded source may contain
syntax for another platform. The lexer retains evidence of a skipped
`@native` annotation until the following declaration consumes it. This lets
the checker distinguish an excluded declaration from a declaration that
survived without its intended platform binding.

[meta-core](../crates/meta-core/src) provides the interner, spans, typed arena
indices and diagnostics. One interner covers all imports. Each top-level
declaration owns a tree, including its methods. A list of arguments is
committed to an arena after its children so that nested calls can allocate
contiguous lists. Checking consumes and releases each tree after lowering.

## Registration and signature solving

The declaration pass collects mutually dependent headers before resolving
members. Primitive types have compact `TyId` values linked to their trusted
declarations. Generic nominal types retain the declaration and canonical
arguments. Member lookup works on both representations.

The [registry](../crates/meta-sema/src/declarations/registry.rs) checks the
kind and arity of each storage binding. Once types are available it validates
operation receivers, parameters, results and literal families. The resolved
[operation IDs](../crates/meta-ir/src/intrinsic.rs) also describe writes and
failure conditions. A method called `add` on an ordinary class follows
ordinary dispatch.

An interface declares requirements. A bodyless member of a native type
inherits the host binding and may specify its own host name. A method with
a Meta body on that type is compiled as a helper or expanded inline.
Explicit native bindings cannot have a Meta body. An optional intrinsic can
provide a checked implementation. The driver selects those bodies with
`--use-fallbacks` before expansion.

[TypeContext](../crates/meta-ir/src/ty.rs) interns types per compilation.
Generic parameters belong to their declaration and overload. Substitution
uses canonical parameter identities. An interface view substitutes its
primary arguments and binds `Self` to the conforming receiver. A projection
such as `S.Key` keeps its associated declaration's requirements.

The [bound solver](../crates/meta-sema/src/bounds.rs) records formal-to-actual
edges and their substitutions while resolving signatures. For example,
`Map<K, V>` contributes `K: MapKey` to the owner of `K`. A second declaration
with a field of the first type can inherit this obligation. The worklist
propagates instantiated bounds, including intersections, until they stop
changing. Conflicting specializations, expanding constraints and dependencies
on out-of-scope parameters produce diagnostics.

Only the owner of a parameter or associated type can acquire an inferred
bound. The [interface checker](../crates/meta-sema/src/interfaces.rs) checks
inherited requirements, aliases and full substituted method constraints.
Shared ancestors contribute a single obligation. Calls and local declarations
in bodies must satisfy the already solved signatures.

## Body checking and evaluation order

The [checker](../crates/meta-sema/src/check.rs) assigns types and source spans
to expressions. A function identity records its owner, spelling and overload
index. Calls retain that identity and their type arguments. This also
preserves the platform binding of a method inherited from a native base.

- Numerical syntax preserves the original digits. Literal checking considers
  the expected type, the other operand and viable overloads. The sign is
  applied before integer range checking. Integer constants use an `i128`
  payload. Decimal text is parsed at the destination precision.
- [Overload resolution](../crates/meta-sema/src/check/overloads.rs) ranks
  per-argument conversions and discards failed trials using pool checkpoints.
  Ordinary calls and operators share this machinery. An exact scalar
  operator can select its registered declaration directly.
- A conversion records its intent and the typed operand. A compound argument
  is evaluated at its own width first. This makes `Float64(5 / 2)` equal
  to 2 and `Float64(5) / 2` equal to 2.5.
- A data class initializes immutable fields in declaration order. Labeled
  `copy` records field slots in argument order. Replacement creates a shallow
  record, preserving omitted fields without rerunning a user initializer.
  Structural equality recurses through comparable fields and enum payloads.
- A class reference can be shared through a read-only binding. Assignment
  checks the actual local, field or paired subscript setter. Compound
  subscript updates evaluate receiver and index once before the operand.
  The enclosing container never needs a recursive update.
- A closure owns its own expression pool and control-flow scope. Capture
  initializers run in the enclosing pool. Async calls carry an explicit
  suspension flag. Guards, short-circuit operands and loop conditions keep
  their original evaluation points.

Patterns store typed constructor indices and payload bindings. The coverage
checker tests reachability against preceding unguarded rows and computes a
missing witness for a non-exhaustive match. The emitters evaluate the subject
once and check the constructor before reading payloads or executing a guard.

## Inlining, specialization and traversal

[Inlining](../crates/meta-ir/src/inline.rs) substitutes typed parameters and
remaps child indices into the caller's arena. A scoped temporary evaluates
an argument once even if the body uses it twice or discards it. A statement
can lift an unconditional temporary. A lazy operand keeps it inside the
expression. Scope arguments remain visible to subsequent passes.

[Specialization](../crates/meta-ir/src/specialize.rs) follows calls that
depend on numeric type evidence. It caches instances by declaration and
concrete arguments. Substitution updates signatures, expression types,
patterns, closures and loops. Private comparison and traversal algorithms
can use concrete witnesses while open call sites retain a generic body.
Swift can project numeric requirements onto protocols. JavaScript rejects
an exported generic operation requiring an unknown width. A host can
instead call a concrete entry point for each width.

A `ForEach` statement stores the source, element type, binding, body and a
traversal plan. The source runs once. The statement survives expansion, so
`break`, `continue` and `return` keep their enclosing control-flow targets.

| Plan | Emission |
| --- | --- |
| Intrinsic | Native list, set, map or Unicode scalar loop. Field-only map access can use the host pair directly. |
| Iterator | Call the resolved `iterator` once and use the cursor's `hasNext` and `next` witnesses. |
| Generic | Resolve the plan again after specialization. Open calls use a Swift protocol bridge or a JavaScript traversal helper. |

A traversal-only bound grants loop access. A user type must provide a
checked `Iterable` conformance with a matching cursor. Direct writes to a
traversed local collection are diagnosed. Callers must prevent structural
edits through aliases and callbacks. Iterate over an explicit snapshot when
the loop needs to edit its source.

## Swift list storage

After specialization, the [Swift storage analysis](../backends/swift/src/storage.rs)
checks each use of a fresh local `MutableList<T>`. A list used only for
intrinsic operations, direct iteration and checked internal calls can use
a Swift array. A return, alias, capture or identity check keeps the wrapper.
The array's copy-on-write behavior preserves `toList()` snapshots.

A synchronous internal function or private method can borrow the array
inside an existing wrapper. The backend checks the call sites and follows
the callee's direct calls to rule out reentrancy and other access paths to
the borrowed list. Writable parameters become `inout [T]` and read-only
parameters use `[T]`. If the proof fails, the function keeps its reference
parameters. Exported signatures always keep the Meta reference type.

## Host code and verification

The [binding guide](bindings.md) describes concrete representations, host
validation, snapshots, reference aliases, overload names and the differences
in native key equivalence. The driver passes a
[`CodegenContext`](../crates/meta-backend/src/lib.rs) containing the specialized
module, output stem and loaded library names to `Backend::generate`. Each
backend selects its native implementations, determines their order and
returns complete files. The CLI writes each `Output` unchanged.

The [JavaScript backend](../backends/javascript/src/stdlib/mod.rs) combines
generated code and imported native bodies before resolving runtime helper
dependencies. It emits matching native declarations into both TypeScript
outputs. The [Swift backend](../backends/swift/src/stdlib/mod.rs) emits
imported implementations in its own source file alongside the generated
declarations. Each backend keeps compiler helpers such as arithmetic,
collection storage and traversal under its own `src/runtime/`.

To add a target, implement [Backend](../crates/meta-backend/src/lib.rs),
register it in `metac::backends` and select the appropriate type evidence
strategy. Check projected signatures, validate host annotations, implement
the required operations and add independent host consumers to
[xtask](../xtask/src/e2e.rs).

Run the [contributor checks](../CONTRIBUTING.md) for Rust, strict TypeScript,
Node and both Swift configurations. The [Parity fixture](../tests/fixtures/Parity.meta)
runs twice per configuration to compare native operations with checked Meta
fallbacks. The arithmetic tests also use an independent widened-integer
oracle. See [compiler performance](compiler-performance.md) for measurements
and their scope.

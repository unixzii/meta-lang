# Meta language guide

This guide describes the implemented compiler, not a roadmap. The examples
in [examples/](../examples/) are complete compilation units.

## Files and declarations

Use UTF-8 `.meta` files. Identifiers start with an ASCII letter or underscore
and continue with ASCII letters, digits, or underscores. The compiler reserves
`_` and the prefixes `__meta` and `MetaRuntime`. Use `//` for line comments and
`/* ... */` for non-nested block comments. Semicolons are optional. Put a
return expression on the same line as `return`.

```swift
import Collections
import "relative/Types.meta"

export func firstOr<T>(items: List<T>, fallback: T) -> T {
    return items.getOrNull(0) ?? fallback
}
```

An identifier after `import` selects an embedded standard module. A quoted
source path ending in `.meta` is relative to its importer. Each file is loaded
once. All imported files share a declaration namespace. `export` makes a
top-level type or function visible to the target language. Public members
of an exported type are visible by default. A public signature may only
mention exported or host types, type parameters and core types.

`func` introduces a function or method. Parameters and result types are
explicit. Omit `-> Unit` for a procedure. Local bindings infer their type
from an initializer unless annotated. `let` fixes a binding, `var` permits
reassignment. There is no implicit truthiness or general numeric conversion.
Integer literals can be typed by a floating-point context. Use `Float64(n)`
to convert an `Int32` expression.

## Data and control flow

- `struct` declares an immutable record with a memberwise constructor. Fields
  use `let`. Record copies preserve any reference fields. Non-generic records
  whose fields are all comparable support fieldwise equality.
- `class` declares a reference type. Fields may be mutable. Methods and
  initializers use explicit `this` for member access. `sameIdentity(a, b)`
  compares compatible references. A class can implement multiple interfaces
  and extend one open host class. See [Native bindings](bindings.md).
- `enum` declares a closed set of named cases without payloads. Qualify a
  value as `Problem.missing`. A `switch` accepts `case missing:` or
  `case .missing:`. Cases are exhaustive and do not fall through.
- `T?` adds a single `null` state. Use `if let value = expression` to bind a
  non-null value, or `expression ?? fallback` to supply a lazy default.
  `null` requires a contextual type. JavaScript host code should use `null`,
  never `undefined`, for absent values.
- `Result<T, E>` carries a success value or an error enum. A contextual
  result type determines the types of `ok(value)` and `err(reason)`.
- Control flow supports `if`, `else if`, `else`, `while`, `for-in`, `switch`,
  `return`, loop `break` and `continue`. The compiler checks return paths
  and rejects unreachable statements.

```swift
export enum Problem {
    case missing, negative
}

export func readCount(value: Int32?) -> Result<Int32, Problem> {
    if let count = value {
        if count < 0 { return err(Problem.negative) }
        return ok(count)
    }
    return err(Problem.missing)
}

export func countOrZero(value: Int32?) -> Int32 {
    switch readCount(value) {
        case ok(count): return count
        case err: return 0
    }
}
```

Use positional arguments or parameter labels in declaration order. Expressions
are evaluated from left to right. Logical `&&`, `||`, and `??` short-circuit.
Assignment supports `=`, `+=`, `-=`, `*=`, `/=` and `%=`. Compound assignment
requires a local or a stable field receiver. Subscript assignment uses `=`.

## Generics and interfaces

Structs, classes, interfaces and top-level functions accept invariant type
parameters. A function infers arguments from its parameters and expected
result, or accepts an explicit specialization such as `identity<Int32>(7)`.
Generic members can refer to the type parameters of the enclosing type.
Methods do not introduce additional type parameters. A top-level generic
function may require one interface per type parameter. For example,
`func read<T: Source<Int32>>(source: T) -> Int32 { return source.read() }`
can rely on the methods of `Source<Int32>`. Bounds are checked after inference.

```swift
export interface Source<T> {
    func read() -> T
}

export interface Cell<E>: Source<E> {
    func write(value: E)
}

export class Box<Item>: Cell<Item> {
    private var value: Item

    init(initial: Item) {
        this.value = initial
    }

    func read() -> Item { return this.value }
    func write(value: Item) { this.value = value }
}
```

An interface is a reference contract with method signatures and `let` or
`var` property requirements. A class declares conformance after `:`. A mutable
field satisfies a read-only requirement. Methods must be public and match the
substituted parameter and result types. Interface conformance does not use
`override`. Refinement can add requirements but cannot redeclare them.
The type checker rejects cycles and ambiguous specializations. Upcasts are
implicit and preserve object identity. There are no downcasts.

JavaScript erases interface declarations and emits their TypeScript shape.
Swift uses class-bound protocols with primary associated types and `any`
existentials. For Swift, an interface can refine one generic parent by
forwarding each of its type parameters exactly once. It may additionally
refine non-generic interfaces.

## Operations on user types

The following conventions apply to any declared type with matching accessible
methods. They require no knowledge of the standard collections.

| Source | Required operation |
| --- | --- |
| `object[key]` | `object.get(key)` |
| `object[key] = value` | `object.set(key, value)` |
| `for item in object { ... }` | Call `iterator()` once, then `hasNext() -> Bool` and `next() -> T` |

## Standard collections

`import Collections` loads [ordinary Meta declarations](../stdlib/Collections.meta).
Without this import the names are available for user-defined declarations.

```swift
let write = mutableListOf(1, 2)
let read: List<Int32> = write
let snapshot = read.snapshot()
write.add(3)
// read.size is 3 and snapshot.size is 2.
// read.add(4) is a compile-time error.
```

`MutableList<T>` refines `List<T>`, and `MutableMap<K, V>` refines `Map<K, V>`.
A read-only reference observes later writes through any mutable alias.
`snapshot()` copies the current structure. Element objects remain shared.
`toMutableList()` and `toMutableMap()` return independent mutable copies.

- Create lists with `listOf(...)` and `mutableListOf(...)`. Supply a type
  argument or expected type for an empty list. Indexing starts at zero.
  `getOrNull` returns `null` for invalid indices. `get` traps out of bounds.
  Mutable lists support `add`, `insert`, `set`, `removeAt` and `clear`.
- Create empty maps with `mapOf<K, V>()` or `mutableMapOf<K, V>()`.
  Use `String`, `Int32` or a simple enum for portable keys. This key contract
  is not a generic constraint enforced by the compiler.
  `get` returns `null` for missing keys. `containsKey` distinguishes a
  missing key from a stored null. `put` and `set` preserve the position of
  existing keys. Removal and reinsertion move a key to the end.
- Iterate over a map directly or through its `entries` list. Both return
  `MapEntry<K, V>` values in insertion order. Mutation is detected on the
  iterator's next check. To mutate during iteration, traverse a snapshot.
  The dense entry representation gives fast indexed reads and linear removal.

## Numbers and text

`Int32` wraps on addition, subtraction, multiplication and negation. Division
truncates toward zero, the remainder has the dividend's sign, and division by
zero is a runtime fault. The minimum signed value divided by -1 wraps to itself.
`Float64` uses host double-precision operations. Floating-point serialization
and NaN payloads are outside the portability contract.

`String` represents Unicode scalar sequences. Equality, ordering and search
do not normalize text. The sequences `"\u{e9}"` and `"e\u{301}"` remain
distinct as values and keys. `+` concatenates strings. Use `scalarCount`,
`utf8Count`, `isEmpty`, `startsWith`, `endsWith`, `contains` and
`sliceScalars(start, endExclusive)`. Scalar slicing may be linear.
There is no ambiguous string `length` or integer subscript.

## Current limits

- No bounds on type declarations, variance, overloads, closures, escaping
  callbacks, asynchronous functions, reflection, or cross-language exceptions.
- `inline` functions must contain one return expression. The compiler rejects
  recursion, virtual inlining and access that would expose private members.
- The language does not prove thread safety or memory safety. Host code owns
  external lifetime, thread affinity and reentrancy contracts. Do not depend
  on finalizer timing or the order of independently scheduled events.
- Generated JavaScript enforces basic scalar and record checks at exported
  boundaries. It does not deeply validate generic arguments, interfaces or
  host objects. Static read-only interfaces do not freeze mutable aliases.
- `--check` validates Meta and the selected binding syntax. Run each native
  toolchain to check imports, availability and host signatures.

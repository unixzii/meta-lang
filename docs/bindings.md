# Native bindings

Use `export` to make a Meta declaration available to a host. Use `@native`
to call a host implementation from Meta. The compiler checks the selected
declaration and its signature. The host compiler or module loader resolves
the actual symbol.

## A collection round trip

Save this module as `Samples.meta`. The first function builds a snapshot.
The second changes an object owned by its caller.

```meta
import Collections

export func doubled(values: List<Int32>) -> List<Int32> {
    let result = mutableListOf<Int32>()
    for value in values { result.add(value * 2) }
    return result.toList()
}

export func increment(values: MutableList<Int32>, index: Int32) -> MutableList<Int32> {
    values[index] += 1
    return values
}
```

Generate the two bindings from the same source.

```sh
metac Samples.meta -t js -o generated
metac Samples.meta -t swift -o generated
```

Call the JavaScript functions with ordinary arrays. The declaration for
`doubled` accepts a `ReadonlyArray<number>`. The declaration for `increment`
requires a writable `Array<number>`.

```js
import { doubled, increment } from "./generated/Samples.mjs";

const values = [1, 2];
const saved = doubled(values);
console.assert(increment(values, 0) === values);
console.assert(values[0] === 2 && saved[0] === 2);
increment(values, 0);
console.assert(values[0] === 3 && saved[0] === 2);
```

In Swift, compile `generated/Samples.swift` into a module named `Samples`.
Keep a mutable reference when several callers need to see the same edits.

```swift
import Samples

let values = MutableList<Int32>([1, 2])
let before = values.toList()
let saved = doubled(before)
precondition(increment(values, 0) === values)
precondition(values.toList() == [2, 2])
precondition(before == [1, 2] && saved == [2, 4])
```

### Collection representations

| Meta | Swift | TypeScript |
| --- | --- | --- |
| `List<T>` | `[T]` | `ReadonlyArray<T>` |
| `MutableList<T>` | `MutableList<T>` | `Array<T>` |
| `Map<K, V>` | `[K: V]` | `ReadonlyMap<K, V>` |
| `MutableMap<K, V>` | `MutableMap<K, V>` | `Map<K, V>` |
| `Set<T>` | `Swift.Set<T>` | `ReadonlySet<T>` |
| `MutableSet<T>` | `MutableSet<T>` | `Set<T>` |

Use `toList()`, `toMap()` and `toSet()` to snapshot mutable storage.
Use `toMutableList()`, `toMutableMap()` and `toMutableSet()` for an independent
editable copy. Collection sizes and indices use `Int32`. An out-of-bounds
read or write fails. Use `getOrNull` on a list when an invalid index is
expected.

Swift snapshot values use native copy-on-write storage. The three mutable
classes wrap that storage and share updates by reference. In JavaScript, a
read-only TypeScript type still allows a writer to hold another alias. The
generated boundary code isolates concrete snapshots on the way in and out,
including nested lists and callback arguments. Holding on to a returned
array and changing its contents cannot overwrite a retained Meta snapshot.
Mutable arguments keep their host identity. Every writer must continue to
supply elements of the declared type after the call.

For a `Map<String, Int32?>`, lookup returns `Int32?`. A missing key and a
stored null both give `null`. Use `containsKey` to distinguish them. In
JavaScript use `map.set(key, null)` for a present null. In a Swift
`[String: Int32?]`, use `updateValue(nil, forKey: key)`. Assigning `nil`
through Swift's dictionary subscript removes the key.

### Map and set keys

The `MapKey` interface restricts keys to the supported integer, floating,
boolean and string representations. A user-defined record cannot acquire
this representation by adding a conformance. TypeScript projects the
constraint to `string | number | boolean | bigint`. Swift projects it to
`Swift.Hashable`. A Swift client can therefore supply additional key types
to an exported generic. Keep keys within Meta's supported set for portable
calls.

Native map and set key equivalence follows the host. Iteration order is
unspecified. These observations are covered by the collection consumers
for [JavaScript](../tests/hosts/Collections.mjs) and
[Swift](../tests/hosts/Collections.swift).

| Two values inserted in a set | JS count | Swift count |
| --- | --- | --- |
| Precomposed é and e followed by U+0301 | 2 | 1 |
| Two NaNs | 1 | 2 |
| Positive and negative zero | 1 | 1 |

Ordinary Meta string equality compares the exact scalar sequence on both
targets. Ordinary floating-point equality treats NaN as unequal to itself.

## Data and identity

A Meta `class` has shared identity. A `let` binding fixes the reference,
and its methods and writable fields can still update the object. Parameters
also retain that identity. Use `sameIdentity` in Meta and `===` in the host
to check whether two references designate the same object.

A `data class` has immutable stored fields. Generated Swift uses a struct.
Generated JavaScript uses a shallowly frozen record. A memberwise initializer
uses field labels in Swift and positional arguments in JavaScript. An explicit
initializer declares its own parameters. A non-public stored field requires
an explicit initializer. In Meta, use labeled replacements
with `copy` to construct an updated record. A field omitted from the call
keeps its previous value, including any reference to a class or mutable
collection.

```meta
import Collections

export data class Item {
    let id: Int32
    let done: Bool
    let events: MutableList<Int32>
}

export func finish(item: Item) -> Item {
    let updated = item.copy(done: true)
    updated.events.add(1)
    return updated
}
```

The caller's item keeps its old `done` value. Both items see the appended
event. The [Values fixture](../tests/fixtures/Values.meta) exercises this
rule through enum payloads, computed properties and list snapshots. Its
[Swift](../tests/hosts/Values.swift) and [JavaScript](../tests/hosts/Values.mjs)
consumers check identity directly. Use an exported Meta function to expose
a specific update to host code. Native value bindings expose only their
declared constructors and operations.

## Numeric values at the host boundary

| Meta | Swift | JavaScript and TypeScript |
| --- | --- | --- |
| `Int8`, `Int16`, `Int32` | Same names | `number`, signed integer in range |
| `UInt8`, `UInt16`, `UInt32` | Same names | `number`, unsigned integer in range |
| `Int64`, `UInt64` | Same names | `bigint`, signed or unsigned integer in range |
| `Float32` | `Float` | `number`, rounded with `Math.fround` |
| `Float64` | `Double` | `number`, double precision |
| `Bool` | `Bool` | `boolean` |

A concrete JavaScript `UInt8` parameter rejects `256`, `-1` and `0.5` with
a `TypeError`. To keep the low byte of a wider integer, expose an `Int32`
parameter and convert it with `UInt8(n)` inside Meta. Pass a JavaScript
literal such as `9007199254740993n` to an `Int64` parameter. Routing it
through `number` first loses a bit of precision.

Use `UInt8(exactly: x)` for a lossless conversion or `UInt8(truncating: x)`
to truncate a finite float toward zero. Both return a nullable result.
`UInt8(clamping: x)` returns a byte, limiting out-of-range values and
infinities to the nearest endpoint and mapping NaN to zero.

Integer operations wrap to the destination width. Division truncates
toward zero and division by zero fails. For the signed minimum divided by
negative one, the quotient is the signed minimum and the remainder is zero.
Floating-point `rounded()` rounds ties away from zero. Generic `min` and
`max` retain their first argument on ties and unordered comparisons,
including signed zero and NaN.

JavaScript erases several integer and floating types to `number`. A generic
body that needs the width for arithmetic requires a concrete entry point.
Keep the algorithm private and export a function for each public width.

```meta
func square<T: Numeric>(x: T) -> T { return x * x }

export func squareInteger(x: Int32) -> Int32 { return square(x) }
export func squareSingle(x: Float32) -> Float32 { return square(x) }
```

The integer multiplication wraps at 32 bits. The single-precision result
rounds after multiplication. A generic function that only forwards its
argument can remain generic at the boundary.

## Text and indices

Strings cross the boundary as JavaScript `string` and Swift `String`.
Checked JavaScript inputs reject isolated UTF-16 surrogates. Meta iterates
Unicode scalars, so a single visible character can produce several values.
Use `scalarCount` or `utf8Count` for explicit units.

| Meta | Swift | JavaScript |
| --- | --- | --- |
| `UnicodeScalar` | `Unicode.Scalar` | A valid scalar value as a number |
| `StringIndex` | `String.Index` | A UTF-16 offset at a scalar boundary |

Treat an index as opaque. Obtain indices from the same string using
`startIndex`, `endIndex`, `indexAfter` and `indexBefore`. Reuse them only
with that string. Slices include the start and exclude the end. An empty
range at the end is valid. Reading a scalar there fails.

The library uses scalar boundaries for `text.trim()` and
`text.replace(part, replacement)`. Trimming removes Unicode whitespace
at both ends. Replacement scans left to right for non-overlapping matches
and leaves the input unchanged for an empty pattern. With `import Collections`,
`split(text, separator)` preserves empty fields, including trailing ones.
An empty separator yields a single field containing the whole input.
Use `join(parts, separator)` to concatenate a list of strings.

## Interface constraints

A Swift protocol represents an exported interface. Its primary associated
types represent the interface parameters. Additional associated types
retain their Meta names. TypeScript uses `extends` and type-only symbol
keys for associated types. A result such as `S.Key` keeps the key type of
the concrete source without requiring a runtime property. See the
[generic collection APIs](../tests/fixtures/Collections.meta) and their
[TypeScript consumer](../tests/hosts/Collections.mts).

Bounds can intersect, as in `K: MapKey & Comparable`. A signature containing
`Map<K, V>` contributes the key requirement to the declaration. A local
`mutableMapOf<K, V>()` needs a bound already present on the signature.
An inherited requirement's `Self` denotes the conforming receiver.

Use `Traversable<T>` for a generic loop and `ListLike<T>`, `MapLike<K, V>`
or `SetLike<T>` for shared read operations. A user-defined collection must
implement `Iterable<T>`, provide a `Cursor: Iterator<T>` and return that
cursor from `iterator()`. Each independent pass needs a fresh cursor.
A class cursor shares its position across aliases. Built-in collections
and strings support loops directly. A traversal bound alone supplies no
manual cursor access. Avoid structural edits during a loop, even through
a callback or alias. Iterate over a snapshot when edits are needed.

## Selecting an implementation

Each directive starts its own line. The selectors `js` and `swift` come
from backend registration. Nested branches are supported. Keep directives
balanced in every branch.

```meta
#if swift
@native("Host.NativeView", storage: arc, construction: direct)
#elseif js
@native("NativeView", module: "./Host.mjs", storage: gc)
#endif
open class NativeView {
    protected init(context: Int32)

    #if swift
    @native("layout(_:)")
    #elseif js
    @native("layout")
    #endif
    protected open func onLayout(width: Int32)
}
```

A bodyless member of a native type inherits the host binding. An active
`@native` can override its name or conversion. A member with a Meta body
runs as Meta code and may be inline. An explicitly native member cannot
also have a body. The compiler reserves `@intrinsic` and `@literal` for the
embedded library.

A conditional around a binding leaves the declaration active. If no
alternative supplies a binding, compilation fails on that target. To make
the whole API target-specific, enclose the entire declaration in `#if`.
Compile every target to exercise its selected names, labels and options.

### Swift

| Binding | Effect |
| --- | --- |
| `@native("CoreGraphics.CGRect")` | Import CoreGraphics and use CGRect |
| `@native("HostView")` | Use a type already in scope |
| `@native("resize(to:)")` | Translate a method name and apply argument labels |
| `@native("init(_:)")` | Delegate to an unlabeled initializer |
| `@native("size.width", as: "CGFloat")` | Read a nested property with a numeric conversion |
| `@native("fetch(_:)", module: "Host")` | Import a module for a top-level function |

The default convention uses unlabeled function parameters and labeled
initializer parameters. An underscore stands for an unlabeled parameter.
On a read-only field, `as:` also converts a matching constructor argument
back to the native type. Property paths and conversion types must be
simple names or dotted paths. Use an adapter for more involved conversions.
Class storage uses ARC. A native data class must obey value semantics.
`storage: arc` and `storage: value` can make these defaults explicit.

### JavaScript

A type or function with `module:` becomes a named ES import. Resolve the
path relative to the generated module. Without `module:` the symbol must
be in scope. A class must support `new` and a base class must also support
`extends`. JavaScript uses direct construction. Put a Swift-specific
initializer annotation and its entire initializer in the Swift branch,
and declare the unlabeled host construction separately in the JS branch.
Method bindings take names and field reads may use dotted paths. Class
storage uses `gc`.

The backend emits `.mjs` with matching `.d.mts` and `.d.ts` declarations.
Use `.d.mts` alongside `.mjs` for NodeNext imports. For plain `.d.ts`
with NodeNext resolution, place the declarations in an ES module package
(`"type": "module"`). Native ES dependencies used as types must supply
their own declarations.

## Exporting overloads

The Meta compiler chooses an overload by its input types. Swift checks the
projected host signatures for collisions. JavaScript exports can share a
name if argument counts differ or at least one position has disjoint runtime
types. For example, a string and a number can select different overloads.
An `Int32` and a `Float64` both reach JavaScript as numbers. Use `@jsName`
to assign separate public names for overlapping signatures.

```meta
export func numberKind(value: Int32) -> String { return "integer" }

@jsName("decimalKind")
export func numberKind(value: Float64) -> String { return "decimal" }

export class Amount {
    let label: String
    init(value: Int32) { this.label = "integer" }

    @jsName("fromDecimal")
    init(value: Float64) { this.label = "decimal" }
}
```

```js
import { Amount, numberKind, decimalKind } from "./Amounts.mjs";

numberKind(42);          // "integer"
decimalKind(42);         // "decimal"
new Amount(42);          // Int32 initializer
Amount.fromDecimal(42);  // Float64 initializer
```

A named initializer exports a static factory. If all initializers are
named, TypeScript makes the constructor private. Put an interface method's
`@jsName` on the requirement so its implementations inherit that name.
Two nullable inputs can overlap at `null`. Generic specializations,
mutable and immutable arrays and callback signatures can also overlap.
Internal overloads need no separate JavaScript entry points.

## Operator bindings

Use `@operator` to select a method in Meta and `@native` to map that method
to the host.

```meta
@native("Backing")
class Storage {
    @operator("[]=")
    #if swift
    @native("writeSlot(at:value:)")
    #elseif js
    @native("writeSlot")
    #endif
    func store(index: Int32, value: Int32)
}

func fill(storage: Storage) {
    storage[0] = 42
}
```

Swift calls `storage.writeSlot(at: 0, value: 42)`. JavaScript calls
`storage.writeSlot(0, 42)`. The same mapping applies to a direct call to
`store`. Exported Meta types expose named methods to host clients.

## Construction and callbacks

An ordinary Meta class is final. It can have one leading native `open`
base and implement interfaces after it. The base needs an accessible
initializer and the subclass needs an explicit `init(...): super(...)`.
An override must match the original parameter types, result and async
flag. Native mappings on the inherited declaration also apply to the
override and to explicit `super` calls.

Initialize fields without defaults by leading assignments to `this.field`
in declaration order. Limit initializer expressions and super arguments to
constants, parameters and value construction. Swift initializes fields
before `super.init`. JavaScript initializes them after `super` returns.
Only direct construction is supported for a base initializer.

An open host base must avoid calling overridable members, publishing the
object or substituting another instance during construction. Use a host
adapter when the platform lifecycle requires it. The [View
fixture](../tests/fixtures/View.meta) and its [Swift](../tests/hosts/View.swift)
and [JavaScript](../tests/hosts/View.mjs) consumers exercise callback
dispatch through a native base class.

## Escaping callbacks

A host can retain a function argument after a call returns. For example,
the [button fixture](../tests/fixtures/Closures.meta) binds a host method
as `func setOnClick(handler: () -> Unit)`.

- Swift emits `@escaping` on direct function parameters and uses native
  weak captures. Host overrides must match the escaping convention.
- JavaScript uses arrow functions and requires `WeakRef` for weak captures.
  Reads translate a cleared target to Meta `null`. TypeScript declarations
  describe callback inputs, results and nullability.

Keep a strong owner for as long as events must be delivered. Use explicit
unregistration when delivery must stop at a specific time. Reclamation
timing differs between hosts. The compiler does not detect reference cycles.

## Enum values

Swift emits native enums with the declared type arguments and case labels.
Qualify the generated `Result` with its module name when necessary, for
example `Enums.Result<Int32, String>`. Use `Swift.Result` for the standard
library type. Meta imposes no `Error` constraint.

JavaScript exports a frozen object per enum. If every case has no payload,
each constant is a string. Otherwise every case value is a frozen object
with a `tag`. Payload-free cases are constants and the other cases are
factories. TypeScript exposes a discriminated union with read-only fields.

| Declaration | JavaScript expression | JavaScript value |
| --- | --- | --- |
| `case idle` in a payload enum | `State.idle` | `{ tag: "idle" }` |
| `case ok(T)` | `Result.ok(42)` | `{ tag: "ok", value: 42 }` |
| `case pair(T, T)` | `State.pair(2, 3)` | `{ tag: "pair", value0: 2, value1: 3 }` |
| `case page(index: Int32, T, cached: Bool)` | `State.page(0, 7, true)` | `{ tag: "page", index: 0, value1: 7, cached: true }` |

A single anonymous payload uses `value`. In a multi-value case, anonymous
fields use their zero-based position in the whole argument list. Labels
must be unique and cannot collide with `tag` or a generated field in the
same case. Freezing is shallow. Referenced objects keep their identity.

## Async bindings

Declare native functions and methods with `async func`. A JavaScript
implementation returns a Promise. A Swift implementation uses an async,
nonthrowing signature. Convert recoverable rejections and thrown errors
to Meta `Result` values in a host adapter. An unexpected rejection may
surface as an unhandled rejection if nobody observes the task.

Swift async output requires Swift 6.2 or newer. Compile generated code
and matching host adapters with the following options.

```sh
swiftc -swift-version 6 -enable-upcoming-feature NonisolatedNonsendingByDefault \
    -parse-as-library -emit-module generated/Scores.swift
```

Generated async functions inherit caller isolation with
`nonisolated(nonsending)`. Async function values use the same convention
through the compiler feature. After awaiting a different actor, execution
resumes in the caller's isolation domain. Without an actor there is no
actor affinity. Suspension can allow reentrancy and a change of thread.
Meta leaves thread safety and UI executor selection to the host.

For a synchronous Swift top-level binding that needs the calling actor,
use `@native("launch", isolation: caller)`. Its host implementation takes
an additional leading `isolation: isolated (any Actor)?` argument. Leave
that argument out of the Meta type and native label list. The Swift
backend forwards isolation through synchronous Meta callers. Affected
functions have a trailing `__metaIsolation` argument defaulted to
`#isolation`. Swift protocol requirements cannot supply defaults. Calls
through those protocols supply `__metaIsolation: #isolation` explicitly.

Native initializers and overrides retain their host signatures. An ordinary
nonisolated host callback cannot recover its caller's actor dynamically.
Invoke callbacks on their agreed actor and use an isolated host adapter
at such boundaries. Keep task handles and non-Sendable results in their
owning isolation domain. Qualify Swift's task type as `_Concurrency.Task`
if the imported Meta `Task` class shadows it.

## Native representation and inlining

The [Geometry module](../stdlib/Geometry.meta) uses `Float64` components.
Swift signatures use `CGPoint`, `CGSize` and `CGRect` directly. JavaScript
exports immutable `Point`, `Size` and `Rect` records.

```meta
import Geometry

export func centeredFrame(center: Point, size: Size) -> Rect {
    let origin = translatedPoint(center, -size.width * 0.5, -size.height * 0.5)
    return rectFrom(origin, size)
}
```

`centeredFrame(Point(5, 4), Size(6, 2))` returns `Rect(2, 3, 6, 2)`.
Both helpers expand at the call site. The Swift binding reads `origin.x`,
`origin.y`, `size.width` and `size.height` directly to preserve negative
dimensions. Inline expansion preserves argument order and evaluation count,
including unused arguments. Expressions under `&&`, `||` and `??` remain lazy.

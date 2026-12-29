# Native bindings

An `external` declaration describes a symbol provided by the host. Meta checks
its declared types and the selected target's annotation syntax. The host
compiler or module loader remains responsible for checking the implementation.

## Selecting an implementation

Use a directive at the beginning of its own line. The selectors `js` and `swift`
come from backend registration. Nested branches are supported. There are no
boolean operators or user-defined constants in this version.

```meta
#if swift
@native("Host.NativeView", storage: arc, construction: direct)
#elseif js
@native("NativeView", module: "./Host.mjs", storage: gc)
#endif
external open class NativeView {
    protected init(context: Int32)

    #if swift
    @native("layout(_:)")
    #elseif js
    @native("layout")
    #endif
    protected open func onLayout(width: Int32)
}
```

A top-level external declaration needs exactly one active `@native`. A member
inherits the type's host identity and uses the source name unless overridden.
An unsupported option or duplicate annotation in the selected branch is an
error. Inactive lines do not participate in parsing or type checking. Keep
directives balanced even in inactive branches.

Use `#if` in the bindings or library implementation wherever possible. Building
one target cannot establish that other targets provide the same API. Test all
promised targets.

## Numeric values at the host boundary

| Meta | Swift | JavaScript and TypeScript |
| --- | --- | --- |
| `Int32` | `Int32` | `number`, signed 32-bit integer |
| `UInt8` | `UInt8` | `number`, integer from 0 through 255 |
| `Float32` | `Float` | `number`, rounded with `Math.fround` |
| `Float64` | `Double` | `number`, double precision |

JavaScript callers must supply a valid byte to a `UInt8` parameter.
Passing `256`, `-1` or `0.5` throws a `TypeError`. To accept a wider
integer and keep its low byte, expose an `Int32` parameter and convert it
with `UInt8(n)` inside Meta. TypeScript's `number` alone cannot enforce
the range. `Float32` rounds both incoming numbers and arithmetic results.
Unannotated decimals and `Float64` operations retain double precision.

## Exporting overloads

Swift clients call overloaded functions, methods and initializers by their
source names. JavaScript exports share a name when the argument counts
differ or at least one argument position has disjoint runtime types. For
example, `describe(42)` and `describe("42")` can use a single entry point.
TypeScript declarations list each exported signature separately.

JavaScript cannot distinguish overloads by numeric type alone. Use
`@jsName` on one or both declarations to separate the host entry points.
The name only affects the JavaScript and TypeScript API.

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

A named initializer exports a static factory. If all initializers are named,
TypeScript makes the constructor private. Put an interface method's
`@jsName` on the requirement so its implementations inherit the same name.

The JavaScript backend rejects overlapping exports. Two nullable arguments
can both accept `null`. Generic specializations and callback signatures can
also erase to the same runtime shape. The compiler never guesses the intended
numeric type by checking whether a number has a fractional part. Internal
overloads do not need JavaScript export names. Host-provided implementations
continue to use `@native` for each binding.

## Operator bindings

Use `@operator` to select a method in Meta and `@native` to map that method
to the host. Keep the operator annotation common to both targets.

```meta
@native("Backing")
external class Storage {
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
`store`. Exported Meta types expose their named methods to host clients.
The compiler generates no JavaScript proxy or Swift operator declaration.

## Swift

| Binding | Effect |
| --- | --- |
| `@native("CoreGraphics.CGRect")` | Import the module and use `CGRect` as the representation |
| `@native("HostView")` | Use a type already in scope |
| `@native("resize(to:)")` | Translate the method name and apply argument labels |
| `@native("init(_:)")` | Delegate to an unlabeled initializer |
| `@native("size.width", as: "CGFloat")` | Read a nested field and convert the value to its Meta representation |
| `@native("fetch(_:)", module: "Host")` | Import a module for an external top-level function |

The default call convention uses unlabeled function parameters and labeled
initializer parameters. Spell out labels when the host uses a different
convention. An underscore stands for an unlabeled parameter. A read-only
field with `as:` also converts a matching constructor argument back to its
native type. Use simple type paths and fields, not arbitrary Swift expressions.
Use an adapter for more involved conversions.

Swift class bindings use ARC. External structs have value semantics.
`storage: arc` and `storage: value` can make these defaults explicit.
A cross-module base class and methods intended for overrides must be open.
Declare a compatible designated initializer and account for any additional
required initializers in a host adapter.

## JavaScript

A type or function with `module:` becomes a named ES import. The path is
relative to the generated module at runtime. Without `module:` the binding
must be in scope. A class must be usable with `new` and, for subclassing,
`extends`. Member bindings accept names, and field reads may use dotted
property paths. JavaScript class storage is `gc`.

The backend emits `.mjs` with `.d.mts` and `.d.ts` declarations. When using
plain `.d.ts` with NodeNext resolution, place it in an ES module package
(`"type": "module"`). Native ES dependencies used as types must supply their
own declarations. Use `.d.mts` alongside `.mjs` for normal NodeNext imports.

## Value types and inout

Meta structs have value semantics. A `let` binding or a plain parameter
allows reads. A `var` binding also allows writes to `var` fields and calls to
`mutating func` methods. Assigning a struct copies its value, including
nested value fields. Class fields keep their object identity.

Swift uses structs and native `inout` parameters. JavaScript uses objects.
Generated Meta code makes the copies required at value boundaries.
Ordinary JavaScript assignment aliases an object, so two JS variables
holding one list observe each other's writes. A mutable JavaScript
`external struct` must implement `__metaCopy()` and return an independent
value. An immutable host representation can omit the hook. A host class
should leave it undefined.

For a Meta declaration such as the following one, use a writable cell
from JavaScript. The same cell can be reused across calls.

```meta
export func increment(value: inout Int32) {
    value += 1
}
```

```js
const count = { value: 41 };
increment(count);
console.log(count.value); // 42
```

```swift
var count: Int32 = 41
increment(&count)
print(count) // 42
```

An `inout` argument must match the parameter type exactly and stay
exclusive during the call. A native implementation must release access
when it returns. In Meta, explicit capture lists can save a value from
an `inout` parameter or a mutating receiver. Implicitly capturing either
would let the write access escape. A function with `inout` parameters
requires a direct call. Initializers, inline functions and variadic
bindings do not take `inout` arguments.

## Interface constraints

A Swift protocol represents an exported interface. Its primary associated
types represent the interface's type parameters. Additional associated
types retain the names from Meta. A Swift struct can use a mutating
method to implement a mutating requirement. A class can satisfy it with
an ordinary method. A generic caller dispatches through the constraint
and keeps the concrete type of the argument.

TypeScript declarations express bounds with `extends` and use type-only
symbol keys for associated types. A function returning `S.Item` therefore
has the precise result type for each concrete argument. These keys require
no runtime properties. The [Values fixture](../tests/fixtures/Values.meta)
has [Swift](../tests/hosts/Values.swift) and [TypeScript](../tests/hosts/Values.mts)
consumers.

## Construction and callbacks

An ordinary Meta class is final. A class may have one leading `external open`
base and may implement interfaces after it. The base needs an accessible
initializer, and the subclass needs an explicit `init(...): super(...)`.
An override must exactly match the original parameter and result types.
Native name mappings on the inherited declaration apply to both the override
and an explicit `super` call.

Only direct construction is supported. A factory can still be exposed as a
separate external function. It cannot serve as a superclass initializer.
Keep field initializers and arguments to `super` limited to constants,
initializer parameters and pure record construction. Fields without defaults
must be initialized by leading assignments to `this.field` in declaration
order. Swift initializes those fields before calling `super.init`.
JavaScript initializes them after `super` returns.

Declaring a base `external open` is a promise that the base does not call
overridable members, publish the object or substitute a different instance
during construction. A binding cannot prove this property. The compiler
rejects directly passing `this` or calling its methods from a Meta initializer.
Use a host adapter when a platform lifecycle does not meet these conditions.

[View.meta](../tests/fixtures/View.meta) and its [Swift](../tests/hosts/View.swift)
and [JavaScript](../tests/hosts/View.mjs) consumers exercise native subclassing.
The Swift host and generated source are separate modules. The test dispatches
through the base class and compares an ordered callback trace.

## Escaping callbacks

Declare a callback parameter with a function type. For example, the
[button fixture](../tests/fixtures/Closures.meta) binds a host method as
`func setOnClick(handler: () -> Unit)`. A host may keep the callback after
the call returns. It decides when to invoke it and when to release it.

- Swift emits `@escaping` on direct function parameters and uses native
  ARC weak captures. Host overrides must match the escaping convention.
- JavaScript emits arrow functions and uses the host's `WeakRef` for weak
  captures. A host that uses this feature must provide `WeakRef`. There is
  no strong fallback. Reads translate a cleared target to Meta `null`.
  TypeScript declarations describe callback inputs, results and nullability.

Reclamation timing differs between hosts. Keep a strong owner for as long
as events must be delivered. Use explicit unregistration when delivery
must stop at a specific time. A weak capture alone cannot enforce that
deadline. The compiler does not check for reference cycles.

## Enum values

Swift emits native enums with the declared type arguments and case labels.
When importing several modules, qualify the generated `Result` with the
module name, for example `Enums.Result<Int32, String>`. Use `Swift.Result`
for the Swift standard library type. Meta imposes no `Error` constraint.

JavaScript exports a frozen object for each enum. If all cases have no
payload, each constant is a string. Otherwise every case is a frozen
object with a `tag` property. Payload-free cases are constants. The other
cases are factories. TypeScript exposes the same name as a discriminated
union with read-only fields.

| Declaration | JavaScript expression | JavaScript value |
| --- | --- | --- |
| `case idle` in a payload enum | `State.idle` | `{ tag: "idle" }` |
| `case ok(T)` | `Result.ok(42)` | `{ tag: "ok", value: 42 }` |
| `case pair(T, T)` | `State.pair(2, 3)` | `{ tag: "pair", value0: 2, value1: 3 }` |
| `case page(index: Int32, T, cached: Bool)` | `State.page(0, 7, true)` | `{ tag: "page", index: 0, value1: 7, cached: true }` |

A single anonymous payload uses `value`. In a multi-value case, anonymous
fields use their zero-based position in the full argument list. Labels
must be unique and cannot collide with `tag` or a generated field in the
same case. Freezing is shallow. Mutating a referenced class instance is
visible through all aliases. Use the generated factories when passing
values from JavaScript.

## Async bindings

Declare native functions and methods with `async func`. Overrides and
interface witnesses must match the async flag. A JS implementation returns
a Promise. A Swift implementation uses an async, nonthrowing signature.
Convert recoverable rejections and thrown errors to Meta `Result` values in
the host adapter. An unexpected rejection is a host failure and can surface
as an unhandled rejection if nobody observes the task.

Swift async output requires Swift 6.2 or newer. Compile generated code and
matching host adapters with the following options. The synchronous subset
does not require these settings.

```sh
swiftc -swift-version 6 -enable-upcoming-feature NonisolatedNonsendingByDefault \
    -parse-as-library -emit-module generated/Scores.swift
```

Generated async functions inherit caller isolation with
`nonisolated(nonsending)`. Async function values use the same convention
through the compiler feature. After awaiting a different actor, execution
resumes in the caller's isolation domain. Without an actor there is no
actor affinity. Suspension can allow reentrancy and a change of thread.
Meta neither checks thread safety nor selects a UI executor.

For a synchronous Swift **top-level** binding that needs the calling actor,
use `@native("launch", isolation: caller)`. Its host implementation takes
an additional leading `isolation: isolated (any Actor)?` argument. Leave
that argument out of the Meta type and the native label list. The Swift
backend forwards isolation through synchronous Meta callers. Affected
functions have a trailing `__metaIsolation` argument defaulted to
`#isolation`. Swift protocol requirements cannot supply defaults, so
native callers through those protocols supply `__metaIsolation: #isolation`
explicitly. The same requirement applies to host implementations.

Native initializers and override signatures remain fixed. An ordinary
nonisolated host callback cannot recover its caller's actor dynamically.
Invoke callbacks on their agreed actor and use an isolated host adapter at
such boundaries. Keep task handles and non-Sendable results in their owning
isolation domain. Host code can qualify Swift's own task type as
`_Concurrency.Task` if the imported Meta `Task` class shadows it.

## Native representation and inlining

Use `import Geometry` to work with points, sizes and rectangles. The
[module](../stdlib/Geometry.meta) uses `Float64` for every component.
Swift signatures use `CGPoint`, `CGSize` and `CGRect` directly. JavaScript
exports immutable `Point`, `Size` and `Rect` records.

```meta
import Geometry

export func centeredFrame(center: Point, size: Size) -> Rect {
    let origin = translatedPoint(center, -size.width * 0.5, -size.height * 0.5)
    return rectFrom(origin, size)
}
```

For example, `centeredFrame(Point(5, 4), Size(6, 2))` returns
`Rect(2, 3, 6, 2)`. Both helpers expand at the call site. Only
`centeredFrame` needs to be exported to call it from the host.

| Meta expression | Result |
| --- | --- |
| `translatedPoint(point, dx, dy)` | A point offset by `dx` and `dy` |
| `scaledSize(size, scale)` | Both dimensions multiplied by the same factor |
| `rectFrom(origin, size)` | A rectangle with the given origin and dimensions |
| `rectOrigin(rect)`, `rectSize(rect)` | The stored origin and dimensions as a `Point` and a `Size` |
| `rectCenter(rect)` | The origin plus half the signed dimensions |
| `translated(rect, dx, dy)` | A rectangle with a shifted origin and unchanged size |
| `signedSizeArea(size)`, `signedArea(rect)` | Width times height, preserving the sign of the product |

The Swift binding reads `origin.x`, `origin.y`, `size.width` and `size.height`
directly. This keeps negative dimensions intact when you take a rectangle
apart and put it back together.

Inline expansion preserves argument evaluation order and count, including
unused arguments. Expressions under `&&`, `||` and `??` remain lazy. Native
representation avoids wrapper objects. The amount of machine code emitted
still depends on the host optimizer and the selected binding.

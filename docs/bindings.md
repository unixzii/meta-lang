# Native bindings

An `external` declaration describes a symbol provided by the host. Meta checks
its declared types and the selected target's annotation syntax. The host
compiler or module loader remains responsible for checking the implementation.

## Selecting an implementation

Use a directive at the beginning of its own line. The selectors `js` and `swift`
come from backend registration. Nested branches are supported. There are no
boolean operators or user-defined constants in this version.

```swift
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
property paths. JavaScript class storage is `gc`. Value bindings require the
host to preserve Meta's immutable struct contract.

The backend emits `.mjs` with `.d.mts` and `.d.ts` declarations. When using
plain `.d.ts` with NodeNext resolution, place it in an ES module package
(`"type": "module"`). Native ES dependencies used as types must supply their
own declarations. Use `.d.mts` alongside `.mjs` for normal NodeNext imports.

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

## Native representation and inlining

[Geometry.meta](../stdlib/Geometry.meta) binds `Rect` to `CGRect` on Swift.
Other targets use a normal exported Meta record. `signedArea` is a Meta
function that disappears at internal call sites. The Swift public signature
uses `CGRect` directly. The binding reads `size.width` and `size.height` to
preserve negative dimensions, which a standardized rectangle accessor can
change.

Inline expansion preserves argument evaluation order and count, including
unused arguments. Expressions under `&&`, `||` and `??` remain lazy. Native
representation avoids wrapper objects. The amount of machine code emitted
still depends on the host optimizer and the selected binding.

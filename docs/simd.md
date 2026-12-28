# SIMD vectors

Use `import SIMD` for fixed-width vectors. For example, blend two RGBA colors
and keep all four channels in the range from zero to one.

```meta
import SIMD

export func blend(a: Float32x4, b: Float32x4, t: Float32) -> Float32x4 {
    let color = lerp(a, b, t)
    return clamp(color, splat(Float32(0)), splat(Float32(1)))
}

export func redToBlue() -> Float32x4 {
    let red = Float32x4(1, 0, 0, 1)
    let blue = Float32x4(0, 0, 1, 1)
    return blend(red, blue, 0.25)
}
```

`redToBlue()` returns `Float32x4(0.75, 0, 0.25, 1)`. Read the blue channel
with `color.z` or `color[2]`. Lanes are immutable. To update a vector stored
in a variable, assign a new value with an expression like `v = v + delta`.

## Construct and read a vector

Pass one scalar per lane in order, or use `splat` to repeat one scalar.
The argument type selects the overload, so `splat(1)` gives an `Int32x4`
and `splat(1.0)` gives a `Float64x2`.

| Type | Fields in order | All ones | Swift representation |
| --- | --- | --- | --- |
| `Float64x2` | `x`, `y` | `splat(1.0)` | `SIMD2<Double>` |
| `Float32x4` | `x`, `y`, `z`, `w` | `splat(Float32(1))` | `SIMD4<Float>` |
| `Int32x4` | `x`, `y`, `z`, `w` | `splat(1)` | `SIMD4<Int32>` |
| `UInt8x16` | `s0` through `s15` | `splat(UInt8(1))` | `SIMD16<UInt8>` |

`v[i]` and `simdLane(v, i)` use a zero-based `Int32` index. An index outside
the vector raises a JavaScript `RangeError` or fails a Swift precondition.

## Calculate with vectors

Use matching vector types for `a` and `b`. Put scalar factors on the right.
A literal like `2` can take the required lane type. Convert a variable of a
different numeric type explicitly, as in `color * Float32(scale)`.

| Expression | Result |
| --- | --- |
| `a + b`, `a - b`, `a * b` | Add, subtract or multiply corresponding lanes |
| `a * scale` | Multiply every lane by the scalar |
| `-a` | Negate each lane of a floating-point vector or an `Int32x4` |
| `a / b`, `a / scale` | Divide floating-point lanes by matching lanes or by a scalar |
| `sum(a)`, `dot(a, b)`, `lengthSquared(a)` | Sum of lanes, sum of products, or `dot(a, a)` |
| `simdMin(a, b)`, `simdMax(a, b)` | Smaller or larger value in each lane |
| `clamp(a, lower, upper)` | Apply the lower and upper vector bounds per lane |
| `addingScaled(a, b, scale)` | Floating-point `a + b * scale` |
| `lerp(a, b, t)` | Floating-point `a + (b - a) * t`, with no clamping |

`Float32x4` rounds each arithmetic step to single precision. Floating-point
sums accumulate in lane order. Integer arithmetic wraps at the lane width.
For byte reductions, `sum`, `dot` and `lengthSquared` widen to `Int32` before
arithmetic. This distinction matters when the product exceeds 255.

```meta
import SIMD

export func squaredEnergy() -> Int32 {
    let full = splat(UInt8(255))
    // Each lane of full * full would wrap to 1.
    return dot(full, full)  // 16 * 255 * 255 = 1040400
}
```

## Call from the host

Swift callers pass native vectors directly. JavaScript uses frozen records
and scalar operations. The generated module exports constructors such as
`new Float32x4(1, 0, 0, 1)` with read-only fields in its TypeScript
declarations. Write the operator expressions in Meta and call the exported
function from JavaScript. See the [Meta fixture](../tests/fixtures/SIMD.meta)
and its [JavaScript](../tests/hosts/SIMD.mjs) and [Swift](../tests/hosts/SIMD.swift)
callers for complete examples.

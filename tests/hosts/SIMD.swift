import SIMD

precondition(exercise())
let position: SIMD2<Double> = advance(SIMD2(1.25, -2), SIMD2(4, 3), 0.5)
precondition(position == SIMD2(3.25, -0.5))
precondition(project(SIMD2(3, 4), SIMD2(1, 0)) == 3)
precondition(divide(SIMD2(8, -6), SIMD2(2, 3)) == SIMD2(-2, 1))

let limit: Float = 16_777_216
let f = SIMD4<Float>(limit, -0.3, 1, 6)
let g = SIMD4<Float>(1, 0.1, 2, -1)
precondition(accumulate(f, g, 1).x == limit)
precondition(accumulate(f, g, 3).y == 0)
precondition(total(SIMD4(limit, 1, -limit, 1)) == 1)
precondition(product(g, g) == SIMD4(1, Float(0.1) * Float(0.1), 4, 1))
let color = blend(SIMD4(-4, 0, 1, 6), SIMD4(0, 0.5, 0, 0), 0.5)
precondition(color == SIMD4(0, 0.25, 0.5, 1))

let a = SIMD4<Int32>(.max, .min, 5, -5)
let b = SIMD4<Int32>(.max, -1, 4, 3)
let result = integers(a, b)
var expected: Int64 = 0
for i in 0..<4 {
    let x = Int64(a[i])
    let y = Int64(b[i])
    expected += x * y
    precondition(result[i] == Int32(truncatingIfNeeded: -x + y * 3 - x * y))
}
precondition(intDot(a, b) == Int32(truncatingIfNeeded: expected))

let seq: SIMD16<UInt8> = sequence()
let other = SIMD16<UInt8>((0..<16).map { UInt8(255 - $0) })
let resultBytes = bytes(seq, other)
let clipped = clip(seq)
for i in 0..<16 {
    precondition(readByte(seq, Int32(i)) == UInt8(i))
    let y = Int(other[i])
    precondition(resultBytes[i] == UInt8(truncatingIfNeeded: i * y + i - y * 2))
    precondition(clipped[i] == UInt8(min(max(i, 3), 12)))
}
let full = SIMD16<UInt8>(repeating: 255)
precondition(byteSum(full) == 4080 && byteDot(full, full) == 1_040_400)
print("simd", byteDot(seq, seq), byteDot(full, full))

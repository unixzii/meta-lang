public typealias Float64x2 = Swift.SIMD2<Double>
public typealias Float32x4 = Swift.SIMD4<Swift.Float>
public typealias Int32x4 = Swift.SIMD4<Int32>
public typealias UInt8x16 = Swift.SIMD16<UInt8>

private func __metaSIMDLane<V: Swift.SIMD>(_ value: V, _ index: Int32) -> V.Scalar {
    precondition(index >= 0 && Int(index) < V.scalarCount, "IndexOutOfBounds")
    return value[Int(index)]
}

// Keep operator adapters local to the generated file.
fileprivate extension Swift.SIMD {
    func __metaLane(_ index: Int32) -> Scalar {
        __metaSIMDLane(self, index)
    }
}

fileprivate extension Swift.SIMD where Scalar: Swift.BinaryFloatingPoint {
    func __metaAdding(_ other: Self) -> Self { self + other }
    func __metaSubtracting(_ other: Self) -> Self { self - other }
    func __metaNegated() -> Self { -self }
    func __metaMultiplied(_ other: Self) -> Self { self * other }
    func __metaScaled(_ factor: Scalar) -> Self { self * factor }
    func __metaDivided(_ other: Self) -> Self { self / other }
    func __metaDividedByScalar(_ divisor: Scalar) -> Self { self / divisor }
}

fileprivate extension Swift.SIMD where Scalar: Swift.FixedWidthInteger {
    func __metaAdding(_ other: Self) -> Self { self &+ other }
    func __metaSubtracting(_ other: Self) -> Self { self &- other }
    func __metaNegated() -> Self { Self.zero &- self }
    func __metaMultiplied(_ other: Self) -> Self { self &* other }
    func __metaScaled(_ factor: Scalar) -> Self { self &* factor }
}

private func __metaByteSum(_ value: UInt8x16) -> Int32 {
    Swift.SIMD16<Int32>(truncatingIfNeeded: value).wrappedSum()
}

private func __metaByteDot(_ a: UInt8x16, _ b: UInt8x16) -> Int32 {
    let x = Swift.SIMD16<Int32>(truncatingIfNeeded: a)
    let y = Swift.SIMD16<Int32>(truncatingIfNeeded: b)
    return (x &* y).wrappedSum()
}

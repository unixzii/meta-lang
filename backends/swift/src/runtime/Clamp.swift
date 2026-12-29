private func __metaClamp<I: Swift.FixedWidthInteger, F: Swift.BinaryFloatingPoint>(
    _ value: F, to: I.Type
) -> I {
    if value.isNaN { return 0 }
    if let exact = I(exactly: value.rounded(.towardZero)) { return exact }
    return value.sign == .minus ? I.min : I.max
}

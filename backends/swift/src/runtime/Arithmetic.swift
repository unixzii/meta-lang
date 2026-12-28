private func __metaDiv(_ a: Int32, _ b: Int32) -> Int32 {
    precondition(b != 0, "DivisionByZero")
    return b == -1 ? 0 &- a : a / b
}

private func __metaRem(_ a: Int32, _ b: Int32) -> Int32 {
    precondition(b != 0, "DivisionByZero")
    return b == -1 ? 0 : a % b
}

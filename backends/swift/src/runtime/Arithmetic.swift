private func __metaDiv<T: Swift.FixedWidthInteger>(_ a: T, _ b: T) -> T {
    precondition(b != 0, "DivisionByZero")
    return a.dividedReportingOverflow(by: b).partialValue
}

private func __metaRem<T: Swift.FixedWidthInteger>(_ a: T, _ b: T) -> T {
    precondition(b != 0, "DivisionByZero")
    return a.remainderReportingOverflow(dividingBy: b).partialValue
}

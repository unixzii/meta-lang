private func __metaGet<T>(_ values: [T], _ index: Int32) -> T? {
    guard values.indices.contains(Int(index)) else { return nil }
    return __metaLift(values[Int(index)])
}

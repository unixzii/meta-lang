// Lifting a generic value that is already nil must not produce .some(.none).
private func __metaLift<T>(_ value: T) -> T? {
    if case Optional<Any>.none = value as Any { return nil }
    return value
}

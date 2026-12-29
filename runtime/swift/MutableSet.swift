public final class MutableSet<T: Swift.Hashable> {
    fileprivate var items: Swift.Set<T>

    public init(_ items: Swift.Set<T> = []) { self.items = items }
    public var size: Int32 { Int32(items.count) }
    public var isEmpty: Bool { items.isEmpty }
    public func contains(_ value: T) -> Bool { items.contains(value) }
    public func add(_ value: T) { items.insert(value) }
    public func remove(_ value: T) { items.remove(value) }
    public func clear() { items.removeAll() }
    public func toSet() -> Swift.Set<T> { items }
    public func toMutableSet() -> MutableSet<T> { MutableSet(items) }
}

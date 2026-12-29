public final class MutableMap<K: Swift.Hashable, V> {
    fileprivate var items: [K: V]

    public init(_ items: [K: V] = [:]) { self.items = items }
    public var size: Int32 { Int32(items.count) }
    public var isEmpty: Bool { items.isEmpty }
    public func containsKey(_ key: K) -> Bool { items.index(forKey: key) != nil }
    public func get(_ key: K) -> V? { items[key].flatMap(__metaLift) }

    // The dictionary subscript removes a key on nil assignment. A Meta
    // nullable entry instead remains present until explicitly removed.
    public func set(_ key: K, _ value: V) { items.updateValue(value, forKey: key) }
    public func remove(_ key: K) { items.removeValue(forKey: key) }
    public func clear() { items.removeAll() }
    public func toMap() -> [K: V] { items }
    public func toMutableMap() -> MutableMap<K, V> { MutableMap(items) }
}

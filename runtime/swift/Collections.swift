public struct List<T>: Collection {
    public typealias Cursor = ListIterator<T>
    public typealias Collection_T = T
    public typealias Iterable_T = T
    private var items: [T]

    fileprivate init(_ items: [T]) { self.items = items }

    public var size: Int32 { Int32(items.count) }
    public var isEmpty: Bool { items.isEmpty }

    public func get(_ index: Int32) -> T {
        precondition(index >= 0 && index < size, "IndexOutOfBounds")
        return items[Int(index)]
    }

    public func getOrNull(_ index: Int32) -> T? {
        guard index >= 0 && index < size else { return nil }
        return __metaLift(items[Int(index)])
    }

    public func iterator() -> Cursor { Cursor(source: self, index: 0) }

    public mutating func set(_ index: Int32, _ value: T) {
        precondition(index >= 0 && index < size, "IndexOutOfBounds")
        items[Int(index)] = value
    }

    public mutating func add(_ value: T) { items.append(value) }

    public mutating func insert(_ index: Int32, _ value: T) {
        precondition(index >= 0 && index <= size, "IndexOutOfBounds")
        items.insert(value, at: Int(index))
    }

    @discardableResult
    public mutating func removeAt(_ index: Int32) -> T {
        precondition(index >= 0 && index < size, "IndexOutOfBounds")
        return items.remove(at: Int(index))
    }

    public mutating func clear() { items.removeAll() }
}

public struct Map<K: Swift.Hashable, V>: Collection {
    public typealias Cursor = ListIterator<MapEntry<K, V>>
    public typealias Collection_T = MapEntry<K, V>
    public typealias Iterable_T = MapEntry<K, V>
    private var items: [K: V] = [:]

    public var size: Int32 { Int32(items.count) }
    public var isEmpty: Bool { items.isEmpty }
    public var entries: List<MapEntry<K, V>> {
        List(items.map { MapEntry(key: $0.key, value: $0.value) })
    }

    public func containsKey(_ key: K) -> Bool { items.index(forKey: key) != nil }

    public func get(_ key: K) -> V? {
        guard let value = items[key] else { return nil }
        return __metaLift(value)
    }

    public func iterator() -> Cursor { entries.iterator() }

    public mutating func set(_ key: K, _ value: V) {
        items.updateValue(value, forKey: key)
    }

    public mutating func put(_ key: K, _ value: V) { set(key, value) }

    public mutating func remove(_ key: K) { items.removeValue(forKey: key) }

    public mutating func clear() { items.removeAll() }
}

public func listOf<T>(_ values: T...) -> List<T> { List(values) }
public func mapOf<K: Swift.Hashable, V>() -> Map<K, V> { Map() }

extension Swift.Dictionary: MapLike {
    public typealias MapLike_K = Key
    public typealias MapLike_V = Value
    public typealias Collection_T = MapEntry<Key, Value>
    public typealias Traversable_T = MapEntry<Key, Value>
    public func __metaIterator() -> Swift.LazyMapSequence<Self, Traversable_T>.Iterator {
        lazy.map { MapEntry(key: $0.key, value: $0.value) }.makeIterator()
    }
    public var size: Int32 { Int32(count) }
    public func containsKey(_ key: Key) -> Bool { index(forKey: key) != nil }
    public func get(_ key: Key) -> Value? { self[key].flatMap(__metaLift) }
}

extension MutableMap: MapLike {
    public typealias MapLike_K = K
    public typealias MapLike_V = V
    public typealias Collection_T = MapEntry<K, V>
    public typealias Traversable_T = MapEntry<K, V>
    public func __metaIterator() -> Swift.LazyMapSequence<[K: V], Traversable_T>.Iterator {
        items.__metaIterator()
    }
}

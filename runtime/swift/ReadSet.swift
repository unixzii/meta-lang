extension Swift.Set: SetLike {
    public typealias SetLike_T = Element
    public typealias Collection_T = Element
    public typealias Traversable_T = Element
    public func __metaIterator() -> Iterator { makeIterator() }
    public var size: Int32 { Int32(count) }
}

extension MutableSet: SetLike {
    public typealias SetLike_T = T
    public typealias Collection_T = T
    public typealias Traversable_T = T
    public func __metaIterator() -> Swift.Set<T>.Iterator { items.makeIterator() }
}

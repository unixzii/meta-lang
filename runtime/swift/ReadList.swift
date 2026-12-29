// Bind native storage to generic Meta constraints without converting the
// collection. Meta and Swift iterations both preserve nullable elements.
extension Swift.Array: ListLike {
    public typealias ListLike_T = Element
    public typealias Collection_T = Element
    public typealias Traversable_T = Element
    public func __metaIterator() -> Iterator { makeIterator() }
    public var size: Int32 { Int32(count) }
    public func get(_ index: Int32) -> Element { self[Int(index)] }
}

extension MutableList: ListLike {
    public typealias ListLike_T = T
    public typealias Collection_T = T
    public typealias Traversable_T = T
    public func __metaIterator() -> [T].Iterator { items.makeIterator() }
}

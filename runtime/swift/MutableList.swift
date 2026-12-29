public final class MutableList<T> {
    fileprivate var items: [T]

    public init(_ items: [T] = []) { self.items = items }
    public var size: Int32 { Int32(items.count) }
    public var isEmpty: Bool { items.isEmpty }
    public func get(_ index: Int32) -> T { items[Int(index)] }
    public func getOrNull(_ index: Int32) -> T? {
        guard items.indices.contains(Int(index)) else { return nil }
        return __metaLift(items[Int(index)])
    }

    public func set(_ index: Int32, _ value: T) { items[Int(index)] = value }
    public func add(_ value: T) { items.append(value) }
    public func insert(_ index: Int32, _ value: T) { items.insert(value, at: Int(index)) }
    @discardableResult public func removeAt(_ index: Int32) -> T { items.remove(at: Int(index)) }
    public func clear() { items.removeAll() }
    public func toList() -> [T] { items }
    public func toMutableList() -> MutableList<T> { MutableList(items) }
}

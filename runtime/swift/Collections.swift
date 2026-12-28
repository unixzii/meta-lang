// Host storage for the generic collection implementations in Collections.meta.
final class MetaBuffer<T> {
    private var elements: [T]

    init(_ elements: [T] = []) { self.elements = elements }

    var size: Int32 { Int32(elements.count) }
    func get(_ index: Int32) -> T { elements[Int(index)] }
    func set(_ index: Int32, _ value: T) { elements[Int(index)] = value }
    func insert(_ index: Int32, _ value: T) { elements.insert(value, at: Int(index)) }
    func removeAt(_ index: Int32) -> T { elements.remove(at: Int(index)) }
    func clear() { elements.removeAll() }
    func copy() -> MetaBuffer<T> { MetaBuffer(elements) }
}

final class MetaKeyIndex<K> {
    private var offsets: [AnyHashable: Int32] = [:]

    // Swift String equality is canonically equivalent. Meta keys compare
    // Unicode scalar sequences exactly, which UTF-8 preserves.
    private func indexKey(_ key: K) -> AnyHashable {
        if let text = key as? String { return AnyHashable(Array(text.utf8)) }
        guard let hashable = key as? AnyHashable else { preconditionFailure("InvalidMapKey") }
        return hashable
    }

    func find(_ key: K) -> Int32 { offsets[indexKey(key)] ?? -1 }
    func record(_ key: K, _ offset: Int32) { offsets[indexKey(key)] = offset }
    func remove(_ key: K) { offsets.removeValue(forKey: indexKey(key)) }
    func clear() { offsets.removeAll() }
}

private func __metaRequire(_ condition: Bool, _ reason: String) {
    precondition(condition, reason)
}

public func listOf<T>(_ values: T...) -> any List<T> {
    ArrayList(storage: MetaBuffer(values))
}

public func mutableListOf<T>(_ values: T...) -> any MutableList<T> {
    ArrayList(storage: MetaBuffer(values))
}

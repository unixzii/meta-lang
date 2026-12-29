// Only generic Traversable loops use this bridge. Concrete Iterable loops
// work directly with the declared cursor and built-in loops use native storage.
public struct __MetaCursorAdapter<C: Iterator>: Swift.IteratorProtocol {
    let cursor: C
    public mutating func next() -> C.Iterator_T? {
        guard cursor.hasNext() else { return nil }
        return .some(cursor.next())
    }
}

extension Iterable {
    public func __metaIterator() -> __MetaCursorAdapter<Cursor> {
        __MetaCursorAdapter(cursor: iterator())
    }
}

extension Swift.String: Traversable {
    public typealias Traversable_T = Unicode.Scalar
    public func __metaIterator() -> String.UnicodeScalarView.Iterator {
        unicodeScalars.makeIterator()
    }
}

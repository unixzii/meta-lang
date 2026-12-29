// Swift can instantiate T? as Value??. Project its single Meta null
// through a writable subscript so nested mutation and inout both work.
extension Optional {
    fileprivate subscript<Value>(__metaFlat _: Value.Type) -> Value? where Wrapped == Value? {
        get { self ?? nil }
        set { self = newValue.map { .some($0) } }
    }
}

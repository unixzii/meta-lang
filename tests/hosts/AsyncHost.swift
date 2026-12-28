private actor Remote {
    func fetch() async -> Int32 {
        await Task.yield()
        return 41
    }
}

open class NativeSource {
    private let remote = Remote()
    public var expected: (any Actor)?
    public private(set) var requests = 0

    public init() {}

    public func checkContext() {
        precondition(expected != nil)
        expected?.preconditionIsolated()
    }

    open nonisolated(nonsending) func fetch() async -> Int32 {
        checkContext()
        requests += 1
        let value = await remote.fetch()
        checkContext()
        return value
    }
}

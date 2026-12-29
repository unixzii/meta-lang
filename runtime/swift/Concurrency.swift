// The native task publishes completion only. The result stays in the caller's
// isolation domain, so even non-Sendable values can be retained and read again.
private final class MetaRuntimeOutput<T> {
    var result: T?
}

public final class Task<T> {
    private let output: MetaRuntimeOutput<T>
    private let completion: _Concurrency.Task<Void, Never>

    fileprivate init(_ output: MetaRuntimeOutput<T>, _ completion: _Concurrency.Task<Void, Never>) {
        self.output = output
        self.completion = completion
    }

    public nonisolated(nonsending) func value() async -> T {
        await completion.value
        return output.result!
    }
}

@discardableResult
public func launch<T>(
    isolation: isolated (any Actor)? = #isolation,
    _ action: @escaping () async -> T
) -> Task<T> {
    let output = MetaRuntimeOutput<T>()
    // Capture the isolated parameter explicitly so the task inherits it.
    // The task retains the output storage but never its own handle.
    let completion = _Concurrency.Task {
        isolation?.preconditionIsolated()
        output.result = .some(await action())
    }
    return Task(output, completion)
}

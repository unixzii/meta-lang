// Contextualize the closure as nonsending so captures stay on the caller's actor.
private nonisolated(nonsending) func __metaSwitch<T>(_ body: () async -> T) async -> T {
    await body()
}

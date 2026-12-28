private nonisolated(nonsending) func __metaCoalesce<T>(
    _ value: T?,
    _ fallback: () async -> T
) async -> T {
    if let value { return value }
    return await fallback()
}

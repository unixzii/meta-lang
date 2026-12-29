import Async
import AsyncHost

private actor Background {
    func exercise() async {
        await checkCalls(isolation: self)
    }
}

private func checkCalls(isolation: isolated any Actor) async {
    let source = Source()
    source.expected = isolation
    let pending = forward(source)
    precondition(source.requests == 0)
    for _ in 0..<2 {
        guard case .ok(42) = await pending.value() else { fatalError("Invalid task result") }
        isolation.preconditionIsolated()
    }
    precondition(source.requests == 1)
    guard case .err(.offline) = await lookup(source, true) else { fatalError("Missing error") }
    let result = await consume(source)
    precondition(result == 42 && source.requests == 2)

    let callback = onClick(source)
    guard case .ok(42) = await callback().value() else { fatalError("Callback failed") }
    precondition(source.requests == 3)
    let retried = await retry(source, true)
    let immediate = await retry(source, false)
    precondition(retried == 42 && immediate == 42 && source.requests == 5)
    let missing = await optionalScore(nil)
    let present = await optionalScore { 5 }
    precondition(missing == 0 && present == 5)

    let handle = shared()
    var first = await handle.value()
    first.add(9)
    let second = await handle.value()
    precondition(first.get(1) == 9 && second.size == 1)
    let score = await updateScore()
    precondition(score == 42)

    let counter = Counter()
    let hit = await read(counter, 3)
    let miss = await read(counter, nil)
    precondition(hit == 31 && miss == 43 && counter.count == 3)
    isolation.preconditionIsolated()
}

private final class Gate {
    var resume: CheckedContinuation<Int32, Never>?
    weak var page: Page?
}

@main struct Demo {
    @MainActor static func main() async {
        await checkCalls(isolation: MainActor.shared)
        await Background().exercise()

        // Discarding the handle must not prevent a scheduled action.
        var called = false
        await withCheckedContinuation { done in
            schedule {
                MainActor.preconditionIsolated()
                called = true
                done.resume()
            }
            precondition(!called)
        }
        precondition(called)

        let gate = Gate()
        var owner: Page? = Page()
        gate.page = owner
        let task = owner!.update {
            await withCheckedContinuation { gate.resume = $0 }
        }
        while gate.resume == nil { await _Concurrency.Task.yield() }
        owner = nil
        precondition(gate.page == nil)
        gate.resume!.resume(returning: 7)
        await task.value()
        await task.value()

        let live = Page()
        await live.update { 8 }.value()
        precondition(live.value == 8)
        print("async 42 31 43 8")
    }
}

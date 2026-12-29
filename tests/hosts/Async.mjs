import assert from "node:assert/strict";
import { Counter, Page, Source, consume, forward, launch, lookup, onClick, optionalScore, read, retry, schedule, shared, updateScore } from "./Async.mjs";

const source = new Source();
const task = forward(source);
assert.equal(source.requests, 0);
const [a, b] = await Promise.all([task.value(), task.value()]);
assert.equal(a, b);
assert.deepEqual(a, { tag: "ok", value: 42 });
assert.equal(source.requests, 1);
assert.deepEqual(await lookup(source, true), { tag: "err", value: "offline" });
assert.equal(await consume(source), 42);
assert.equal(source.requests, 2);

const click = onClick(source);
assert.deepEqual(await click().value(), { tag: "ok", value: 42 });
assert.equal(source.requests, 3);
assert.equal(await retry(source, true), 42);
assert.equal(await retry(source, false), 42);
assert.equal(source.requests, 5);
assert.equal(await optionalScore(null), 0);
assert.equal(await optionalScore(async () => 5), 5);

const handle = shared();
const first = await handle.value();
first.add(9);
const second = await handle.value();
assert.equal(first.get(1), 9);
assert.equal(second.size, 1);
assert.equal(await updateScore(), 42);

const counter = new Counter();
assert.equal(await read(counter, 3), 31);
assert.equal(await read(counter, null), 43);
assert.equal(counter.count, 3);

const events = [];
schedule(() => events.push("scheduled"));
events.push("sync");
await launch(async () => {}).value();
assert.deepEqual(events, ["sync", "scheduled"]);

const live = new Page();
const update = live.update(async () => 8);
await update.value();
await update.value();
assert.equal(live.value, 8);

// Clear the weak target between the start and completion of the request.
// The test does not rely on the garbage collector running on a deadline.
const NativeWeakRef = globalThis.WeakRef;
let cleared = false;
try {
  globalThis.WeakRef = class extends NativeWeakRef {
    deref() { return cleared ? undefined : super.deref(); }
  };
  const owner = new Page();
  const pending = owner.update(async () => {
    cleared = true;
    return 7;
  });
  await pending.value();
  assert.equal(owner.value, 0);
} finally {
  globalThis.WeakRef = NativeWeakRef;
}
console.log("async 42 31 43 8");

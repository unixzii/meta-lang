import assert from "node:assert/strict";
import { Controller, Handler, apply, exercise, makeCounter, reentrant, sendTo } from "./Closures.mjs";
import { NativeButton } from "./Host.mjs";

const next = makeCounter(2147483647);
assert.equal(next(), -2147483648);
assert.equal(next(), -2147483647);
assert.equal(apply(3, String), "3");
assert.equal(new Handler(x => x * 2).run(3), 6);
assert.throws(() => new Handler(3), TypeError);
assert.equal(sendTo(null)(1), false);

const button = new NativeButton();
const owner = new Controller();
const changes = [];
owner.onChange = value => changes.push(value);
owner.bind(button, 5);
button.click();
button.click();
assert.equal(sendTo(owner)(2), true);
assert.deepEqual(changes, [5, 10, 12]);

// Simulate a cleared target deterministically. GC scheduling is host-specific.
const NativeWeakRef = globalThis.WeakRef;
let cleared = false;
try {
  globalThis.WeakRef = class extends NativeWeakRef {
    deref() { return cleared ? undefined : super.deref(); }
  };
  const other = new Controller();
  other.bind(button, 3);
  const send = sendTo(other);
  button.click();
  assert.equal(send(4), true);
  cleared = true;
  button.click();
  assert.equal(send(4), false);
  assert.equal(other.total, 7);
} finally {
  globalThis.WeakRef = NativeWeakRef;
}
console.log("closures", exercise(), changes.at(-1));
assert.equal(reentrant(), 117);

import assert from "node:assert/strict";
import { Counter, Item, checkValues, finish } from "./Values.mjs";

const counter = new Counter();
const events = [1];
const old = new Item(5, false, counter, events);
const [current] = finish([old], 0);
assert.ok(Object.isFrozen(current));
assert.equal(old.done, false);
assert.equal(current.done, true);
assert.equal(current.counter, counter);
assert.equal(current.events, events);
events.push(2);
counter.value = 5;
assert.equal(old.score, 7);
assert.equal(current.score, 7);
assert.equal(checkValues(), true);
console.log("values", current.id, current.score);

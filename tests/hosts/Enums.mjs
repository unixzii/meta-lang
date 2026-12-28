import assert from "node:assert/strict";
import { Probe, Problem, Result, Slot, State, describe, equal, make, pick, readSlot, stop } from "./Enums.mjs";

const pair = State.pair(40, 2);
const expected = Result.ok(pair);
assert.deepEqual(make(40), { tag: "ok", value: { tag: "pair", value0: 40, value1: 2 } });
assert.ok([State, State.idle, pair, expected].every(Object.isFrozen));
assert.equal(equal(expected, make(40)), true);
assert.equal(equal(expected, make(41)), false);
assert.equal(equal(expected, make(null)), false);
assert.equal(describe(make(null)), "offline");
assert.equal(describe(make(-1)), "exact");
const decomposed = Result.err(Problem.response(404, "e\u0301"));
assert.equal(describe(decomposed), "other");
assert.equal(equal(make(-1), decomposed), false);
assert.equal(describe(Result.err(Problem.response(503, "retry"))), "retry");
assert.equal(describe(Result.ok(State.page(0, 7, true))), "cached");
assert.equal(describe(Result.ok(State.loaded(0))), "empty");
assert.equal(describe(Result.ok(State.idle)), "idle");
assert.equal(pick(40), 42);

const p = new Probe();
assert.equal(p.run(), 0);
assert.deepEqual([p.subjects, p.guards, p.effects], [1, 0, 0]);
p.state = pair;
const hit = p.run();
assert.equal(p.first(), 40);
p.state = State.pair(-1, 7);
const miss = p.run();
assert.deepEqual([p.subjects, p.guards, p.effects], [3, 2, 2]);
p.state = State.loaded(1);
assert.equal(readSlot(Slot.entry(null)), 0);
assert.equal(readSlot(Slot.entry(42)), 42);
assert.equal(stop(State.loaded(2)), 2);
assert.equal(stop(State.idle), 5);

console.log("enums", hit, miss, p.first());

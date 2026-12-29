import assert from "node:assert/strict";
import * as m from "./Semantics.mjs";

assert.equal(m.optionalResult(null), 17);
assert.equal(m.optionalResult(23), 23);
assert.equal(m.missingRecord(null), true);
assert.equal(m.missingRecord(m.pair(1, "a")), false);
assert.equal(m.repeatedCondition(), 3);
assert.equal(Object.is(m.extreme(0, -0), 0), true);
assert.equal(Object.is(m.extreme(-0, 0), -0), true);
assert.equal(m.extreme(1, NaN), 1);
assert.equal(Number.isNaN(m.extreme(NaN, 1)), true);
assert.equal(m.evaluation(), 2434);
assert.equal(m.explain(null), "missing");
assert.equal(m.explain(-1), "negative");
assert.equal(m.explain(0), "zero");
assert.equal(m.explain(7), "positive");
assert.equal(m.pair(11, "hello").second, "hello");
assert.equal(m.sumTo(100), 5050);
assert.equal(m.isSquare(new m.Size(7, 7)), true);
assert.equal(m.isSquare(new m.Size(7, 4)), false);
assert.deepEqual(m.inset({ width: 101, height: 80 }, 60), new m.Size(1, 0));
assert.equal(m.unicodeProbe("\u{1f469}\u{200d}\u{1f4bb}"), true);
assert.equal(m.equalText("e\u0301", "\u00e9"), false);
assert.throws(() => m.countScalars("\ud800"), TypeError);
assert.throws(() => m.sumTo(0.5), TypeError);
assert.throws(() => m.arithmetic(1, 0), /DivisionByZero/);

for (const line of process.argv.slice(2)) {
  const [a, b] = line.split(",").map(Number);
  console.log(m.arithmetic(a, b));
}

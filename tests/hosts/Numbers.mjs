import assert from "node:assert/strict";
import * as m from "./Numbers.mjs";

assert.equal(m.lowByte(-1), 255);
assert.equal(m.lowByte(256), 0);
assert.equal(m.lowByte(-257), 255);
assert.equal(m.widen(255), 255);
assert.equal(m.byteOr(null), 255);
assert.equal(m.byteOr(-0), 0);
assert.deepEqual([0, 128, 255].map(m.classify), [-1, 0, 1]);
for (const invalid of [-1, 256, 1.5, NaN, Infinity, null, undefined, "1", true]) {
  assert.throws(() => m.widen(invalid), TypeError);
  assert.throws(() => new m.Sample(invalid, 0), TypeError);
}
assert.throws(() => m.byteMath(1, 0), /DivisionByZero/);
assert.throws(() => m.zeroDivisor(1), /DivisionByZero/);
for (let a = 0; a < 256; a++) {
  for (let b = 1; b < 256; b++) {
    const numerator = ((a + b) * 3 - 1) % 256;
    assert.equal(m.byteMath(a, b), (Math.floor(numerator / b) + a % b) % 256);
  }
}

const limit = 2 ** 24;
assert.equal(m.precise(limit), 1);
assert.equal(m.increment(limit), 0);
assert.equal(m.rounded(limit + 1), limit);
assert.equal(m.narrow(limit + 1), limit);
assert.equal(m.rounded(-0), -0);
assert.equal(m.narrow(Number.MAX_VALUE), Infinity);
assert.ok(Number.isNaN(m.rounded(NaN)));
assert.equal(m.normalized(1), Math.fround(1 / 255));
assert.equal(m.literals().gain, Math.fround(0.1));
assert.equal(m.mix({ channel: 3, gain: 0.1 }, -0.3), 0);
assert.throws(() => m.rounded("1"), TypeError);
assert.throws(() => m.mix({ channel: 3, gain: null }, 0), TypeError);
assert.equal(m.contextual(0.5, 30), true);
let reads = 0;
assert.equal(m.readGain(() => { reads++; return limit + 1; }), limit);
assert.equal(reads, 1);
assert.equal(m.readGain(() => null), 0);
assert.throws(() => m.byteReader()(256), TypeError);
const meter = new m.Meter();
meter.gain = limit + 1;
assert.equal(meter.update(-limit), 0);
assert.equal(m.kinds(), 1234);
console.log("numbers", m.lowByte(-1), m.increment(limit));

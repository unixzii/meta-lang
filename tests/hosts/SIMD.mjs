import assert from "node:assert/strict";
import * as m from "./SIMD.mjs";

assert.ok(m.exercise());
const position = new m.Float64x2(1.25, -2);
assert.deepEqual(m.advance(position, new m.Float64x2(4, 3), 0.5), new m.Float64x2(3.25, -0.5));
assert.equal(m.project(new m.Float64x2(3, 4), new m.Float64x2(1, 0)), 3);
assert.deepEqual(m.divide(new m.Float64x2(8, -6), new m.Float64x2(2, 3)), new m.Float64x2(-2, 1));
assert.throws(() => position.lane(2), /IndexOutOfBounds/);

const limit = 2 ** 24;
const f = new m.Float32x4(limit + 1, -0.3, 1, 6);
const g = new m.Float32x4(1, 0.1, 2, -1);
assert.equal(f.x, limit);
assert.equal(m.accumulate(f, g, 1).x, limit);
assert.equal(m.accumulate(f, g, 3).y, 0);
assert.equal(m.total(new m.Float32x4(limit, 1, -limit, 1)), 1);
assert.deepEqual(m.product(g, g), new m.Float32x4(1, Math.fround(0.1) ** 2, 4, 1));
assert.deepEqual(m.blend(new m.Float32x4(-4, 0, 1, 6), new m.Float32x4(0, 0.5, 0, 0), 0.5),
  new m.Float32x4(0, 0.25, 0.5, 1));

const x = [2147483647, -2147483648, 5, -5];
const y = [2147483647, -1, 4, 3];
const a = new m.Int32x4(...x);
const b = new m.Int32x4(...y);
const products = x.map((v, i) => Math.imul(v, y[i]));
assert.equal(m.intDot(a, b), products.reduce((s, v) => s + v, 0) | 0);
assert.deepEqual(m.integers(a, b), new m.Int32x4(...x.map((v, i) => (-v + 3 * y[i] - products[i]) | 0)));

const seq = m.sequence();
const other = Array.from({ length: 16 }, (_, i) => 255 - i);
const bytes = m.bytes(seq, new m.UInt8x16(...other));
const clipped = m.clip(seq);
assert.ok(Object.isFrozen(bytes));
for (let i = 0; i < 16; i++) {
  assert.equal(m.readByte(seq, i), i);
  assert.equal(bytes.lane(i), (i * other[i] + i - other[i] * 2) & 255);
  assert.equal(clipped.lane(i), Math.min(Math.max(i, 3), 12));
}
assert.throws(() => m.readByte(seq, -1), /IndexOutOfBounds/);
assert.throws(() => m.readByte(seq, 16), /IndexOutOfBounds/);
assert.throws(() => new m.UInt8x16(...other.slice(1), 256), TypeError);
const full = new m.UInt8x16(...Array(16).fill(255));
assert.equal(m.byteSum(full), 4080);
assert.equal(m.byteDot(full, full), 1040400);
console.log("simd", m.byteDot(seq, seq), m.byteDot(full, full));

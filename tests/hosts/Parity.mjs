import assert from "node:assert/strict";
import * as m from "./Parity.mjs";

assert.equal(m.extract([0, -1, 7]), 7);
for (const select of [m.smaller, m.larger]) {
  assert.ok(Number.isNaN(select(NaN, 1)));
  assert.equal(select(1, NaN), 1);
  assert.equal(select(0, -0), 0);
  assert.equal(select(-0, 0), -0);
}
assert.equal(m.traversal(), true);
assert.equal(m.algorithms(), true);
assert.equal(m.arithmetic(2.5), true);
assert.equal(m.wide(0n), 9007199254740993n);
assert.equal(m.unsigned(0n), 18446744073709551615n);
assert.equal(m.unsigned(1n), 0n);
assert.throws(() => m.wide(0), TypeError);
assert.throws(() => m.unsigned(-1n), TypeError);
assert.equal(m.floatLiteral(), 1 + 2 ** -23);
for (const x of [0, 1, 65535, 2147483649, 4294967295]) {
  assert.equal(m.product(x), Number(BigInt.asUintN(32, BigInt(x) ** 2n)));
}
for (const x of [NaN, Infinity, -Infinity, 2 ** 31, -(2 ** 31) - 1]) {
  assert.equal(m.narrow(x), null);
  assert.equal(m.exact(x), null);
}
assert.equal(m.narrow(-2.9), -2);
assert.equal(m.exact(1.2), null);
assert.equal(m.exact(1), 1);
assert.deepEqual([NaN, -Infinity, Infinity, -1, 127.9, 256].map(m.clamped), [0, 0, 255, 0, 127, 255]);
for (const s of ["", "a", "é", "e\u0301", "👩‍💻", "a☃🐳z", "\u0000\u007f\u0080\u0800"]) {
  assert.ok(m.unicode(s));
  assert.equal(m.reversed(s), Array.from(s).reverse().join(""));
  assert.equal(m.bytes(s), Buffer.byteLength(s));
}
assert.throws(() => m.unicode("\ud800"), TypeError);
console.log("parity", m.product(4294967295), m.bytes("👩‍💻"));

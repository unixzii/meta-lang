import * as m from "./SIMD.mjs";

const p = new m.Float64x2(1, 2);
const moved: m.Float64x2 = m.advance(p, p, 0.5);
const f = new m.Float32x4(0, 1, 2, 3);
const scaled: m.Float32x4 = m.accumulate(f, f, 2);
const i = new m.Int32x4(0, 1, 2, 3);
const result: m.Int32x4 = m.integers(i, i);
const bytes: m.UInt8x16 = m.clip(m.sequence());
const lane: number = bytes.lane(15);
// @ts-expect-error Vector lanes are immutable.
bytes.s15 = 0;
// @ts-expect-error A scale must be a scalar.
m.accumulate(f, f, f);
// @ts-expect-error The two-lane vector cannot be used as a four-lane vector.
m.product(f, p);

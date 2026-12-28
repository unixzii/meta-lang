import assert from "node:assert/strict";
import {
  Point, Rect, Size, areaOfSize, center, frame, move, movedOrigin, resized, scaledArea,
} from "./Geometry.mjs";

const rect = { x: 3, y: 4, width: -5, height: 6 };
const moved = move(rect, 4, 5);
assert.ok(Object.isFrozen(moved));
assert.deepEqual(moved, new Rect(7, 9, -5, 6));
assert.equal(scaledArea(rect, 2), -60);

const origin = movedOrigin(rect, 0.25, -1.5);
const size = resized(rect, 0.5);
assert.ok(Object.isFrozen(origin) && Object.isFrozen(size));
assert.deepEqual(origin, new Point(3.25, 2.5));
assert.deepEqual(size, new Size(-2.5, 3));
assert.equal(areaOfSize(size), -7.5);
assert.deepEqual(frame(origin, size), new Rect(3.25, 2.5, -2.5, 3));
assert.deepEqual(center(rect), new Point(0.5, 7));
const flat = frame({ x: -2, y: 3 }, { width: 0, height: -4 });
assert.deepEqual(center(flat), new Point(-2, 1));
assert.throws(() => new Point("1", 2), TypeError);
assert.throws(() => areaOfSize({ width: 1 }), TypeError);
console.log("geometry", scaledArea(moved, 2));

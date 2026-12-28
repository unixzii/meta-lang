import assert from "node:assert/strict";
import { Rect, move, scaledArea } from "./Geometry.mjs";

const rect = { x: 3, y: 4, width: -5, height: 6 };
const moved = move(rect, 4, 5);
assert.ok(Object.isFrozen(moved));
assert.deepEqual(moved, new Rect(7, 9, -5, 6));
assert.equal(scaledArea(rect, 2), -60);
console.log("geometry", scaledArea(moved, 2));

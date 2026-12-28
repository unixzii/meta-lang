import assert from "node:assert/strict";
import { Box, demo, readThroughAlias } from "./Cells.mjs";

const cell = new Box(3);
const source = cell;
assert.equal(readThroughAlias(cell, 9), 9);
assert.equal(source.read(), 9);
assert.equal(demo(), 42);
console.log("cells", demo(), source.read());

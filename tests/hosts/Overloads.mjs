import assert from "node:assert/strict";
import { Table, describe, exercise, numberAsDecimal, numberAsInteger } from "./Overloads.mjs";

assert.equal(describe(42), "integer");
assert.equal(describe("42"), "text");
assert.equal(describe(42, 16), "radix");
assert.throws(() => describe(false), TypeError);
assert.equal(numberAsInteger(42), 10);
assert.equal(numberAsDecimal(42), 20);
const table = new Table("seed");
assert.equal(table.read("0"), 7);
assert.equal(table.read(1), 8);
assert.equal(table.score(42), 3);
assert.equal(table.scoreDecimal(42), 4);
assert.equal(new Table(42).seed, 42);
assert.equal(Table.fromDecimal(42).seed, 9);
assert.throws(() => new Table(false), TypeError);
assert.equal(exercise(), 70);
console.log("overloads", exercise());

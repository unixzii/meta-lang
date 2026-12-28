import assert from "node:assert/strict";
import { Vector, arithmetic, document, evaluation, indexed, lookup } from "./Operators.mjs";

const root = document();
assert.deepEqual(indexed(root), { tag: "missing" });
assert.deepEqual(root.field("0").value, { tag: "text", value: "key" });
const child = root.field("items").element(0);
assert.deepEqual(child.field("name").value, { tag: "text", value: "Meta" });
assert.deepEqual(child.field("choice").value, { tag: "integer", value: 1 });
assert.deepEqual(child.field("ratio").value, { tag: "decimal", value: 0.5 });
assert.deepEqual(child.field("active").value, { tag: "boolean", value: true });
const count = lookup(root);
assert.deepEqual(count, { tag: "integer", value: 42 });
child.putInteger("count", 3);
assert.equal(lookup(root).value, 3);

const product = arithmetic(new Vector(8, 4), new Vector(5, 2));
assert.equal(product, 30);
assert.equal(evaluation(), 12342);
console.log("operators", count.value, product, evaluation());

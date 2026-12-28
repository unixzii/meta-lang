import assert from "node:assert/strict";
import {
  JSONKind, Result, checkNumbers, checkPaths, jsonArray, jsonFloat64, jsonObject, names,
  nestedFailure, parseJSON, rebuild, scalars, stringifyJSON,
} from "./JSONDocument.mjs";

function ok(result) {
  assert.equal(result.tag, "ok", String(result.value));
  return result.value;
}

const text = '{"0":"zero","users":[{"name":"\\uD83C\\uDF19","id":1.0,"active":true,"x":null},{"name":"Lin","id":41}],"fraction":0.5,"large":2147483648}';
const root = ok(parseJSON(text));
assert.ok(checkPaths(root));
assert.ok(checkNumbers());
assert.deepEqual(JSON.parse(ok(names(text))), ["🌙", "Lin"]);
assert.deepEqual(JSON.parse(ok(rebuild(root))), {
  text: "last", enabled: false, count: 2, ratio: 0.5, child: { name: "Lin", id: 41 },
  ["__proto__"]: null, items: ["a\nb", false, 42, 1.5, null, { name: "🌙" }, ["zero"]],
});
assert.deepEqual(JSON.parse(ok(scalars())), ["Meta", -1, true, 0.25]);
assert.equal(root.field("constructor").kind, JSONKind.missing);
assert.equal(root.field("__proto__").kind, JSONKind.missing);
for (const value of [null, false, 0, "a\n\"🌙", [], {}]) {
  assert.deepEqual(JSON.parse(ok(stringifyJSON(ok(parseJSON(JSON.stringify(value)))))), value);
}
assert.deepEqual(names("{"), Result.err("invalidJSON"));
assert.deepEqual(names('{"users":[{}]}'), Result.err("missingValue"));
assert.deepEqual(parseJSON('"\\ud800"'), Result.err("invalidJSON"));
assert.deepEqual(stringifyJSON(root.field("missing")), Result.err("missingValue"));
assert.deepEqual(stringifyJSON(ok(parseJSON("[1e400]"))), Result.err("nonFiniteNumber"));
assert.deepEqual(nestedFailure(0), Result.err("missingValue"));
for (const n of [Infinity, -Infinity, NaN]) {
  assert.deepEqual(nestedFailure(n), Result.err("nonFiniteNumber"));
  assert.deepEqual(jsonFloat64(n), Result.err("nonFiniteNumber"));
}

let object, array;
const snapshot = ok(jsonObject(o => {
  object = o;
  o.putResult("items", jsonArray(a => {
    array = a;
    a.add(1);
  }));
}));
object.put("items", false);
array.addValue(snapshot);
assert.deepEqual(JSON.parse(ok(stringifyJSON(snapshot))), { items: [1] });
console.log("json", root.field("users").size);

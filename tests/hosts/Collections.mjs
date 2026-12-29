import assert from "node:assert/strict";
import { distinctCount, doubled, firstOr, lookupOr, listProbe, mapProbe, nested, listOf, mapOf } from "./Collections.mjs";

const list = listOf(1);
list.add(2);
const copy = doubled(list);
list.set(0, 7);
list.insert(1, 3);
assert.equal(list.removeAt(1), 3);
assert.equal(copy.get(0), 1);
assert.equal(copy.size, 4);
assert.equal(copy.get(3), 4);
assert.equal(list.get(0), 7);
assert.equal(list.getOrNull(-1), null);
assert.equal(firstOr(list, 9), 7);
const cursor = list.iterator();
list.clear();
assert.equal(list.isEmpty, true);
assert.equal(firstOr(list, 9), 9);
assert.equal(cursor.next(), 7);
assert.equal(cursor.next(), 2);
assert.equal(cursor.hasNext(), false);
assert.throws(() => cursor.next(), /IndexOutOfBounds/);
assert.throws(() => list.get(0), /IndexOutOfBounds/);

function checkEntries(iterator, expected) {
  const remaining = new Map(Object.entries(expected));
  while (iterator.hasNext()) {
    const { key, value } = iterator.next();
    assert.equal(remaining.get(key), value);
    assert.equal(remaining.delete(key), true);
  }
  assert.equal(remaining.size, 0);
}

const map = mapOf();
map.put("a", null);
map.put("b", 2);
map.put("c", 3);
assert.equal(map.containsKey("a"), true);
assert.equal(lookupOr(map, "a"), 33);
assert.equal(lookupOr(map, "missing"), 33);
assert.equal(lookupOr(map, "b"), 2);
assert.equal(firstOr(listOf(null), 9), 9);
assert.equal(map.containsKey("d"), false);
const before = map.entries;
map.remove("a");
map.set("b", 4);
map.put("a", 5);
assert.equal(map.size, 3);
assert.equal(map.get("a"), 5);
assert.equal(map.get("b"), 4);
checkEntries(before.iterator(), { a: null, b: 2, c: 3 });
const iterator = map.iterator();
map.clear();
checkEntries(iterator, { a: 5, b: 4, c: 3 });
assert.equal(map.isEmpty, true);

assert.equal(distinctCount(listOf(true, false, true)), 2);
assert.equal(nested(), true);
assert.equal(listProbe(), 32);
assert.equal(mapProbe(), 9);
console.log("collections", listProbe(), mapProbe());

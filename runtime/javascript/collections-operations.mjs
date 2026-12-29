function __metaIndex(items, index, inserting = false) {
  if ((index | 0) !== index || index < 0 || index >= items.length + Number(inserting)) {
    throw new RangeError("IndexOutOfBounds");
  }
  return index;
}

function __metaGet(items, index) {
  return items[__metaIndex(items, index)];
}

function __metaSet(items, index, value) {
  items[__metaIndex(items, index)] = value;
}

function __metaInsert(items, index, value) {
  items.splice(__metaIndex(items, index, true), 0, value);
}

function __metaRemoveAt(items, index) {
  return items.splice(__metaIndex(items, index), 1)[0];
}

function __metaValues(collection, kind, mutable, check) {
  const list = kind === Array;
  if (!(list ? Array.isArray(collection) : collection instanceof kind)) {
    throw new TypeError("Expected a native collection");
  }
  __metaInt32(list ? collection.length : collection.size);
  if (!mutable) {
    if (list) return Array.from(collection, check);
    const copy = new kind();
    for (const item of collection) {
      const checked = check(item);
      if (kind === globalThis.Map) copy.set(checked[0], checked[1]);
      else copy.add(checked);
    }
    return copy;
  }
  for (const item of collection) check(item);
  return collection;
}

function __metaReadSize(value) {
  return __metaInt32(Array.isArray(value) ? value.length : value.size);
}

function __metaReadEmpty(value) {
  if (Array.isArray(value)) return value.length === 0;
  if (value instanceof globalThis.Set || value instanceof globalThis.Map) return value.size === 0;
  return value.isEmpty;
}

function __metaReadList(value, index) {
  return Array.isArray(value) ? __metaGet(value, index) : value.get(index);
}

function __metaReadMap(value, key) {
  return value instanceof globalThis.Map ? value.has(key) : value.containsKey(key);
}

function __metaReadSet(value, item) {
  return value instanceof globalThis.Set ? value.has(item) : value.contains(item);
}

function __metaTraversal(source, makeEntry) {
  if (Array.isArray(source) || source instanceof globalThis.Set) return source;
  if (source instanceof globalThis.Map) return (function* () {
    for (const [key, value] of source) yield makeEntry(key, value);
  })();
  if (typeof source === "string") return (function* () {
    for (const scalar of source) yield scalar.codePointAt(0);
  })();
  const cursor = source.iterator();
  return (function* () {
    while (cursor.hasNext()) yield cursor.next();
  })();
}

function __metaKey(value) {
  if (typeof value === "string") return __metaText(value);
  if (typeof value === "number" || typeof value === "boolean" || typeof value === "bigint") return value;
  throw new TypeError("Expected a native key");
}

function __metaGetOrNull(items, index) {
  return index < 0 || index >= items.length ? null : items[index];
}

// Host storage for the generic collection implementations in Collections.meta.
class MetaBuffer {
  #elements;

  constructor(elements = []) { this.#elements = elements; }
  get size() { return this.#elements.length; }
  get(index) { return this.#elements[index]; }
  set(index, value) { this.#elements[index] = value; }
  insert(index, value) { this.#elements.splice(index, 0, value); }
  removeAt(index) { return this.#elements.splice(index, 1)[0]; }
  clear() { this.#elements.length = 0; }
  copy() { return new MetaBuffer(this.#elements.slice()); }
}

class MetaKeyIndex {
  #offsets = new globalThis.Map();

  find(key) { return this.#offsets.get(key) ?? -1; }
  record(key, offset) { this.#offsets.set(key, offset); }
  remove(key) { this.#offsets.delete(key); }
  clear() { this.#offsets.clear(); }
}

function __metaRequire(condition, reason) {
  if (!condition) throw new RangeError(reason);
}

export function listOf(...values) {
  return new ArrayList(new MetaBuffer(values));
}

export function mutableListOf(...values) {
  return new ArrayList(new MetaBuffer(values));
}

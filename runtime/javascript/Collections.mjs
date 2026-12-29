// Copies share their backing store until a write. Copy elements at the
// boundary so mutations of a nested value never reach another collection.
export class List {
  #items;
  #shared = false;

  constructor(items) { this.#items = items; }

  __metaCopy() {
    const copy = new List(this.#items);
    this.#shared = copy.#shared = true;
    return copy;
  }

  #writable() {
    if (this.#shared) {
      this.#items = this.#items.slice();
      this.#shared = false;
    }
    return this.#items;
  }

  #check(index, end = this.size) {
    if (!Number.isInteger(index) || index < 0 || index >= end) throw new RangeError("IndexOutOfBounds");
  }

  get size() { return this.#items.length; }
  get isEmpty() { return this.size === 0; }

  get(index) {
    this.#check(index);
    return __metaCopy(this.#items[index]);
  }

  getOrNull(index) {
    return index < 0 || index >= this.size ? null : this.get(index);
  }

  iterator() { return new ListIterator(this, 0); }

  set(index, value) {
    this.#check(index);
    this.#writable()[index] = __metaCopy(value);
  }

  add(value) { this.#writable().push(__metaCopy(value)); }

  insert(index, value) {
    this.#check(index, this.size + 1);
    this.#writable().splice(index, 0, __metaCopy(value));
  }

  removeAt(index) {
    this.#check(index);
    return __metaCopy(this.#writable().splice(index, 1)[0]);
  }

  clear() {
    this.#items = [];
    this.#shared = false;
  }
}

export class Map {
  #items;
  #shared = false;

  constructor(items) { this.#items = items; }

  __metaCopy() {
    const copy = new Map(this.#items);
    this.#shared = copy.#shared = true;
    return copy;
  }

  #writable() {
    if (this.#shared) {
      this.#items = new globalThis.Map(this.#items);
      this.#shared = false;
    }
    return this.#items;
  }

  get size() { return this.#items.size; }
  get isEmpty() { return this.size === 0; }
  get entries() { return new List(Array.from(this.#items, ([k, v]) => new MapEntry(k, v))); }

  containsKey(key) { return this.#items.has(key); }
  get(key) { return __metaCopy(this.#items.get(key) ?? null); }
  iterator() { return this.entries.iterator(); }
  set(key, value) { this.#writable().set(key, __metaCopy(value)); }
  put(key, value) { this.set(key, value); }
  remove(key) { this.#writable().delete(key); }
  clear() {
    this.#items = new globalThis.Map();
    this.#shared = false;
  }
}

export function listOf(...values) { return new List(values.map(__metaCopy)); }
export function mapOf() { return new Map(new globalThis.Map()); }

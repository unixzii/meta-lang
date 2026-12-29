// Keep the native tree private. Only undefined represents a failed lookup.
let __metaJSONRaw;

export class JSONValue {
  #raw;

  static { __metaJSONRaw = node => node.#raw; }

  constructor(token, raw) {
    if (token !== __metaJSONRaw) throw new TypeError("Use a JSON factory");
    this.#raw = raw;
  }

  get kind() {
    if (this.#raw === undefined) return JSONKind.missing;
    if (this.#raw === null) return JSONKind.nullValue;
    if (Array.isArray(this.#raw)) return JSONKind.array;
    return typeof this.#raw;
  }

  get size() {
    if (this.kind === JSONKind.array) return this.#raw.length;
    if (this.kind === JSONKind.object) return Object.keys(this.#raw).length;
    return null;
  }

  field(key) {
    if (this.kind !== JSONKind.object || !Object.hasOwn(this.#raw, key)) return __metaJSONMissing;
    return __metaJSONNode(this.#raw[key]);
  }

  element(index) {
    if (!Array.isArray(this.#raw) || !Number.isInteger(index) || index < 0 || index >= this.#raw.length) {
      return __metaJSONMissing;
    }
    return __metaJSONNode(this.#raw[index]);
  }

  get string() { return typeof this.#raw === "string" ? this.#raw : null; }
  get bool() { return typeof this.#raw === "boolean" ? this.#raw : null; }
  get int32() { return Number.isInteger(this.#raw) && (this.#raw | 0) === this.#raw ? this.#raw | 0 : null; }
  get float64() { return Number.isFinite(this.#raw) ? this.#raw : null; }

  iterator() {
    const length = Array.isArray(this.#raw) ? this.#raw.length : 0;
    return new JSONIterator(length, i => this.element(i));
  }

  members() {
    const keys = this.kind === JSONKind.object ? Object.keys(this.#raw) : [];
    return new JSONMembers(this, keys);
  }
}

function __metaJSONNode(raw) { return new JSONValue(__metaJSONRaw, raw); }
const __metaJSONMissing = __metaJSONNode(undefined);

export class JSONIterator {
  #length;
  #read;
  #index;

  constructor(length, read, index = 0) {
    this.#length = length;
    this.#read = read;
    this.#index = index;
  }

  __metaCopy() { return new JSONIterator(this.#length, this.#read, this.#index); }
  hasNext() { return this.#index < this.#length; }
  next() {
    if (!this.hasNext()) throw new RangeError("IndexOutOfBounds");
    return this.#read(this.#index++);
  }
}

export class JSONMembers {
  #object;
  #keys;

  constructor(object, keys) {
    this.#object = object;
    this.#keys = keys;
  }

  iterator() {
    return new JSONIterator(this.#keys.length, i => {
      const key = this.#keys[i];
      return new JSONMember(key, this.#object.field(key));
    });
  }
}

// JS accepts isolated surrogate escapes. Check decoded keys and strings
// only when the input can contain one, keeping the common parse path native.
function __metaJSONCheckText(key, value) {
  __metaText(key);
  return typeof value === "string" ? __metaText(value) : value;
}

export function parseJSON(text) {
  try {
    const check = /\\u[dD][89a-fA-F]/.test(text) ? __metaJSONCheckText : undefined;
    return Result.ok(__metaJSONNode(globalThis.JSON.parse(__metaText(text), check)));
  } catch {
    return Result.err(JSONError.invalidJSON);
  }
}

export function stringifyJSON(value) {
  const raw = __metaJSONRaw(value);
  if (raw === undefined) return Result.err(JSONError.missingValue);
  try {
    // JSON.parse can produce Infinity on overflow. Never serialize it as null.
    return Result.ok(globalThis.JSON.stringify(raw, (_, item) => {
      if (typeof item === "number" && !Number.isFinite(item)) throw JSONError.nonFiniteNumber;
      return item;
    }));
  } catch (error) {
    return Result.err(error === JSONError.nonFiniteNumber ? error : JSONError.encodingFailed);
  }
}

export function jsonNull() { return __metaJSONNode(null); }
export function jsonString(value) { return __metaJSONNode(__metaText(value)); }
export function jsonBool(value) {
  if (typeof value !== "boolean") throw new TypeError("Expected Bool");
  return __metaJSONNode(value);
}
export function jsonInt32(value) {
  if ((value | 0) !== value) throw new TypeError("Expected Int32");
  return __metaJSONNode(value);
}
export function jsonFloat64(value) {
  return Number.isFinite(value) ? Result.ok(__metaJSONNode(value)) : Result.err(JSONError.nonFiniteNumber);
}

function __metaJSONBuild(build, array) {
  // Null-prototype storage treats "__proto__" like any other JSON key.
  const storage = array ? [] : Object.create(null);
  let failure;
  function write(key, raw) {
    if (failure !== undefined) return;
    if (raw === undefined) failure = JSONError.missingValue;
    else if (typeof raw === "number" && !Number.isFinite(raw)) failure = JSONError.nonFiniteNumber;
    else storage[key] = raw;
  }
  function scalar(key, value) {
    if (typeof value === "string") __metaText(value);
    else if (typeof value !== "number" && typeof value !== "boolean") throw new TypeError("Expected a JSON scalar");
    write(key, value);
  }
  function child(key, result) {
    if (result.tag === "err") failure ??= result.value;
    else write(key, __metaJSONRaw(result.value));
  }
  build(array ? {
    add(value) { scalar(storage.length, value); },
    addValue(value) { write(storage.length, __metaJSONRaw(value)); },
    addResult(result) { child(storage.length, result); },
  } : {
    put(key, value) { scalar(__metaText(key), value); },
    putValue(key, value) { write(__metaText(key), __metaJSONRaw(value)); },
    putResult(key, result) { child(__metaText(key), result); },
  });
  if (failure !== undefined) return Result.err(failure);
  // A retained builder may still be used. Snapshot only this container.
  return Result.ok(__metaJSONNode(array ? storage.slice() : Object.assign(Object.create(null), storage)));
}

export function jsonObject(build) { return __metaJSONBuild(build, false); }
export function jsonArray(build) { return __metaJSONBuild(build, true); }

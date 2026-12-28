function __metaText(value) {
  if (typeof value !== "string" || /[\uD800-\uDFFF]/u.test(value)) {
    throw new TypeError("Expected a string of Unicode scalars");
  }
  return value;
}

function __metaCompare(lhs, rhs) {
  const a = Array.from(lhs);
  const b = Array.from(rhs);
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    const diff = a[i].codePointAt(0) - b[i].codePointAt(0);
    if (diff !== 0) return diff;
  }
  return a.length - b.length;
}

function __metaSlice(value, start, end) {
  const scalars = Array.from(value);
  if (start < 0 || start > end || end > scalars.length) throw new RangeError("IndexOutOfBounds");
  return scalars.slice(start, end).join("");
}

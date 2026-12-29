function __metaText(value) {
  if (typeof value !== "string" || /[\uD800-\uDFFF]/u.test(value)) {
    throw new TypeError("Expected a string of Unicode scalars");
  }
  return value;
}

function __metaCompare(lhs, rhs) {
  let i = 0;
  while (i < lhs.length && i < rhs.length) {
    const a = lhs.codePointAt(i), b = rhs.codePointAt(i);
    if (a !== b) return a - b;
    i += a > 0xffff ? 2 : 1;
  }
  return lhs.length - rhs.length;
}

function __metaScalarCount(value) {
  let count = 0;
  for (const _ of value) count++;
  return __metaInt32(count);
}

function __metaUtf8Count(value) {
  let count = 0;
  for (const item of value) {
    const scalar = item.codePointAt(0);
    count += scalar < 128 ? 1 : scalar < 2048 ? 2 : scalar < 65536 ? 3 : 4;
  }
  return __metaInt32(count);
}

function __metaUnicodeScalar(value) {
  if (!Number.isInteger(value) || value < 0 || value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff)) {
    throw new TypeError("Expected UnicodeScalar");
  }
  return value;
}

function __metaBoundary(text, index) {
  if (!Number.isInteger(index) || index < 0 || index > text.length || /[\uDC00-\uDFFF]/.test(text.charAt(index))) {
    throw new RangeError("IndexOutOfBounds");
  }
  return index;
}

function __metaScalar(text, index) {
  if (index === text.length) throw new RangeError("IndexOutOfBounds");
  return text.codePointAt(__metaBoundary(text, index));
}

function __metaAdvance(text, index) {
  return index + (__metaScalar(text, index) > 65535 ? 2 : 1);
}

function __metaRetreat(text, index) {
  if (__metaBoundary(text, index) === 0) throw new RangeError("IndexOutOfBounds");
  return index - (/[\uDC00-\uDFFF]/.test(text[index - 1]) ? 2 : 1);
}

function __metaSubstring(text, start, end) {
  if (end < start) throw new RangeError("IndexOutOfBounds");
  return text.slice(__metaBoundary(text, start), __metaBoundary(text, end));
}

function __metaSlice(text, start, end) {
  if (start < 0 || start > end) throw new RangeError("IndexOutOfBounds");
  let offset = 0;
  for (let i = 0; i < start; i++) offset = __metaAdvance(text, offset);
  let limit = offset;
  for (let i = start; i < end; i++) limit = __metaAdvance(text, limit);
  return text.slice(offset, limit);
}

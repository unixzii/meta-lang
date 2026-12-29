function __metaInt32(value) {
  if ((value | 0) !== value) throw new TypeError("Expected Int32");
  return value | 0;
}

function __metaUInt32(value) {
  if ((value >>> 0) !== value) throw new TypeError("Expected UInt32");
  return value >>> 0;
}

function __metaFloat64(value) {
  if (typeof value !== "number") throw new TypeError("Expected Float64");
  return value;
}

function __metaBool(value) {
  if (typeof value !== "boolean") throw new TypeError("Expected Bool");
  return value;
}

function __metaDiv(lhs, rhs) {
  if (rhs === 0) throw new RangeError("DivisionByZero");
  return Math.trunc(lhs / rhs);
}

function __metaRem(lhs, rhs) {
  if (rhs === 0) throw new RangeError("DivisionByZero");
  return lhs % rhs;
}

function __metaInteger(value, low, high) {
  if (!Number.isInteger(value) || value < low || value > high) throw new TypeError("Expected a fixed-width integer");
  return value || 0;
}

function __metaWide(value, low, high) {
  if (typeof value !== "bigint" || value < low || value > high) throw new TypeError("Expected a 64-bit integer");
  return value;
}

function __metaWideFloat32(value) {
  // Round once at 24 significant bits, including a tie at an odd mantissa.
  const n = value < 0n ? -value : value;
  if (n < 16777216n) return Number(value);
  const shift = BigInt(n.toString(2).length - 24);
  const half = 1n << (shift - 1n);
  const rounded = (n + half - 1n + ((n >> shift) & 1n)) >> shift;
  return Number((value < 0n ? -rounded : rounded) << shift);
}

function __metaConvertInteger(value, low, high, mode) {
  if (mode === "clamp") {
    if (Number.isNaN(value)) value = 0;
    if (value <= low) return low;
    if (value >= high) return high;
  }
  if (typeof value === "number") {
    if (!Number.isFinite(value) || (mode === "exact" && !Number.isInteger(value))) return null;
    value = Math.trunc(value);
  }
  if (value < low || value > high) return null;
  return typeof low === "bigint" ? BigInt(value) : Number(value) || 0;
}

function __metaExactFloat(value, result) {
  if (typeof value === "bigint") return BigInt(result) === value ? result : null;
  return result === value ? result : null;
}

function __metaRound(value) {
  return Math.sign(value) * Math.round(Math.abs(value));
}

function __metaEquals(lhs, rhs) {
  return typeof lhs === "object" ? lhs.equals(rhs) : lhs === rhs;
}

function __metaLessThan(lhs, rhs) {
  if (typeof lhs === "string") return __metaCompare(lhs, rhs) < 0;
  return typeof lhs === "object" ? lhs.lessThan(rhs) : lhs < rhs;
}

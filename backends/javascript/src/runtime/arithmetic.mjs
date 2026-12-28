function __metaInt32(value) {
  if ((value | 0) !== value) throw new TypeError("Expected Int32");
  return value | 0;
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
  return (lhs / rhs) | 0;
}

function __metaRem(lhs, rhs) {
  if (rhs === 0) throw new RangeError("DivisionByZero");
  return (lhs % rhs) | 0;
}

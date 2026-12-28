function __metaSIMDLane(value, index) {
  const count = value instanceof UInt8x16 ? 16 : value instanceof Float64x2 ? 2 : 4;
  if (!Number.isInteger(index) || index < 0 || index >= count) {
    throw new RangeError("IndexOutOfBounds");
  }
  return count === 16 ? value["s" + index] : value["xyzw"[index]];
}

function __metaUInt8(value) {
  if (typeof value !== "number" || (value & 255) !== value) throw new TypeError("Expected UInt8");
  return value & 255;
}

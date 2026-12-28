function __metaFloat32(value) {
  if (typeof value !== "number") throw new TypeError("Expected Float32");
  return Math.fround(value);
}

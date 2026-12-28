function __metaCallback(value) {
  if (typeof value !== "function") throw new TypeError("Expected a function");
  return value;
}

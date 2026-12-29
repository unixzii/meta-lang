// Generated value types and native value containers implement this hook.
// Reference objects and frozen scalar records can be shared unchanged.
function __metaCopy(value) {
  return typeof value?.__metaCopy === "function" ? value.__metaCopy() : value;
}

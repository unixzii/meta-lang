// Evaluate subscripts from the root out and write them back in reverse order.
// Each getter and key expression runs exactly once, even on a nested path.
function __metaAccess(body) {
  const writes = [];
  const at = (base, key, get, set) => {
    const cell = { value: __metaCopy(get(base, key)) };
    writes.push(() => set(base, key, cell.value));
    return cell;
  };
  const finish = () => {
    for (let i = writes.length - 1; i >= 0; --i) writes[i]();
  };
  const result = body(at);
  if (result instanceof Promise) return result.finally(finish);
  finish();
  return result;
}

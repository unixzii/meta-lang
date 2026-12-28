// Queue the body even if it never suspends. Reading the handle never restarts it.
export function launch(action) {
  const result = Promise.resolve().then(action);
  return Object.freeze({ value: () => result });
}

// Queue the body even if it never suspends. Reading the handle never restarts it.
export class Task {
  #result;
  constructor(action) { this.#result = Promise.resolve().then(action); }
  value() { return this.#result.then(__metaCopy); }
}

export function launch(action) { return new Task(action); }

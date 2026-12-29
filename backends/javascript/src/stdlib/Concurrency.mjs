// Queue the body even if it never suspends. Reading the handle never restarts it.
let __metaTaskView;

export class Task {
  #result;
  #project;

  static {
    // Attach boundary conversion once to the original handle. Every read
    // projects from the retained result and preserves the task's identity.
    __metaTaskView = (task, project) => {
      task.#project ??= project;
      return task;
    };
  }

  constructor(action) { this.#result = Promise.resolve().then(action); }
  value() { return this.#project ? this.#result.then(this.#project) : this.#result; }
}

export function launch(action) { return new Task(action); }

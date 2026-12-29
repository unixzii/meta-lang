export class Task<T> {
  private constructor();
  value(): Promise<T>;
}

export function launch<T>(action: () => Promise<T>): Task<T>;

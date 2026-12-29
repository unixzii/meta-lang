export class List<T> implements Collection<T> {
  private constructor();
  readonly [__meta_Cursor]: ListIterator<T>;
  readonly size: number;
  readonly isEmpty: boolean;
  get(index: number): T;
  getOrNull(index: number): T | null;
  iterator(): ListIterator<T>;
  set(index: number, value: T): void;
  add(value: T): void;
  insert(index: number, value: T): void;
  removeAt(index: number): T;
  clear(): void;
}

export class Map<K extends string | number | boolean, V> implements Collection<MapEntry<K, V>> {
  private constructor();
  readonly [__meta_Cursor]: ListIterator<MapEntry<K, V>>;
  readonly size: number;
  readonly isEmpty: boolean;
  readonly entries: List<MapEntry<K, V>>;
  containsKey(key: K): boolean;
  get(key: K): V | null;
  iterator(): ListIterator<MapEntry<K, V>>;
  set(key: K, value: V): void;
  put(key: K, value: V): void;
  remove(key: K): void;
  clear(): void;
}

export function listOf<T>(...values: T[]): List<T>;
export function mapOf<K extends string | number | boolean, V>(): Map<K, V>;

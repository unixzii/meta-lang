export class JSONIterator<T> {
  private constructor();
  hasNext(): boolean;
  next(): T;
}

export class JSONMembers {
  private constructor();
  iterator(): JSONIterator<JSONMember>;
}

export class JSONValue {
  private constructor();
  #private;
  readonly kind: JSONKind;
  readonly size: number | null;
  readonly string: string | null;
  readonly bool: boolean | null;
  readonly int32: number | null;
  readonly float64: number | null;
  field(key: string): JSONValue;
  element(index: number): JSONValue;
  iterator(): JSONIterator<JSONValue>;
  members(): JSONMembers;
}

export interface JSONObjectBuilder {
  put(key: string, value: string | boolean | number): void;
  putValue(key: string, value: JSONValue): void;
  putResult(key: string, value: Result<JSONValue, JSONError>): void;
}

export interface JSONArrayBuilder {
  add(value: string | boolean | number): void;
  addValue(value: JSONValue): void;
  addResult(value: Result<JSONValue, JSONError>): void;
}

export function parseJSON(text: string): Result<JSONValue, JSONError>;
export function stringifyJSON(value: JSONValue): Result<string, JSONError>;
export function jsonNull(): JSONValue;
export function jsonString(value: string): JSONValue;
export function jsonBool(value: boolean): JSONValue;
export function jsonInt32(value: number): JSONValue;
export function jsonFloat64(value: number): Result<JSONValue, JSONError>;
export function jsonObject(build: (object: JSONObjectBuilder) => void): Result<JSONValue, JSONError>;
export function jsonArray(build: (array: JSONArrayBuilder) => void): Result<JSONValue, JSONError>;

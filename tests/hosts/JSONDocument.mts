import {
  JSONValue, jsonArray, jsonNull, parseJSON, stringifyJSON, stringifyJSONObject,
} from "./JSONDocument.mjs";
import type { JSONError, Result } from "./JSONDocument.mjs";

const input = parseJSON("[]");
const output: Result<string, JSONError> = stringifyJSONObject(obj => {
  obj.put("n", 42);
  obj.putValue("value", jsonNull());
  obj.putResult("items", jsonArray(array => {
    array.add(true);
    array.addResult(input);
    if (input.tag === "ok") {
      const node: JSONValue = input.value.element(0);
      const name: string | null = node.field("name").string;
      array.addValue(node);
      stringifyJSON(node);
      // @ts-expect-error A parsed node is read-only.
      node.add(1);
      // @ts-expect-error Null must be explicit.
      array.add(name);
    }
  }));
});
// @ts-expect-error Nodes can only be created by the library.
new JSONValue();

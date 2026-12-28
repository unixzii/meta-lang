import { Vector, arithmetic, document, lookup } from "./Operators.mjs";
import type { JsonDoc, JsonValue, Readable } from "./Operators.mjs";

const root = document();
const read: Readable<JsonDoc> = root;
const count: JsonValue = lookup(read);
if (count.tag === "integer") {
    const value: number = count.value;
    root.putInteger("count", value);
}
const v = new Vector(1, 2);
const product: number = arithmetic(v, v.scaled(2));
// @ts-expect-error The string and integer entry points retain their own types.
read.element("0");
// @ts-expect-error A read-only interface has no setter.
read.putText("name", "changed");
// @ts-expect-error The typed setter does not coerce strings to numbers.
root.putInteger("count", "42");

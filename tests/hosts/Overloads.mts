import { Table, advance, describe, exercise, numberAsDecimal, numberAsInteger } from "./Overloads.mjs";
import type { Lookup } from "./Overloads.mjs";

const n: number = advance(advance(40));
// @ts-expect-error Scalar arguments are passed by value.
advance({ value: 40 });
const view: Lookup = new Table("seed");
const kind: string = describe(view.read(1));
const other: string = describe(view.read("name"), 16);
const table: Table = Table.fromDecimal(numberAsDecimal(42));
const score: number = table.scoreDecimal(numberAsInteger(exercise()));
// @ts-expect-error There is no boolean overload.
describe(false);
// @ts-expect-error The string overload takes one argument.
describe("text", 16);
// @ts-expect-error Neither initializer accepts a boolean.
new Table(false);
// @ts-expect-error The interface still checks its two signatures.
view.read(true);

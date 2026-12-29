import { MaybeBox, roundTrip, Editor, type Formatter, type Series, type Access, Pair, Picker, Span, exchange, first, increment, countWhere } from "./Values.mjs";

const cellBox = { value: new MaybeBox<number>(42) };
const current: number | null = roundTrip(cellBox);
const editor: Formatter = new Editor();
const word = { value: "hello" };
editor.apply(word, text => editor.apply(text));
const message: string = editor.apply(word.value);
const span = new Span(7, 12);
function pointOf<S extends Series>(value: S) {
  return value.at(0);
}
const start: number = span.at(0);
const access: Access<number> = span;
const item: number | null = first(span);
const picked: number | null = new Picker().pick(span);
const label: string = new Pair(1, 2).choose("?", n => String(n));
const cell = { value: countWhere(span, x => x >= 7) };
increment(cell);
exchange(cell, { value: 1 });
// @ts-expect-error An inout argument needs writable storage.
increment(1);
// @ts-expect-error Span.Item is a number.
const text: string | null = first(span);

import { Counter, Item, finish } from "./Values.mjs";
const item = new Item(5, false, new Counter(), []);
const updated: readonly Item[] = finish([item], 0);
updated[0].counter.value++;
updated[0].events.push(3);
const score: number = updated[0].score;
// @ts-expect-error Stored data fields are immutable.
updated[0].done = false;
// @ts-expect-error A snapshot cannot be resized.
updated.push(item);

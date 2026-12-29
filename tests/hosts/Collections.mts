import { Archive, Box, Cache, Choice, Holder, Retained, collectionKind, mutableKind, IndexStore, distinctCount, doubled, editMap, echoSet, firstOr, increment, lookup } from "./Collections.mjs";

const list: ReadonlyArray<number> = doubled([1, 2]);
const first: number = firstOr(list, 0);
const alias: number[] = increment([first], 0);
const map = editMap(new Map<string, number | null>());
map.set("foo", null);
const found: number | null = lookup(new IndexStore(new Cache(map)), "key");
const count: number = distinctCount([true, false]);
const set: ReadonlySet<string> = echoSet(new Set(["a"]));
new Archive([list]).visit(row => {
  // @ts-expect-error Callbacks receive snapshots.
  row.push(1);
});
// @ts-expect-error A read-only array is not mutable.
increment(list, 0);
// @ts-expect-error The requirement propagates through both wrapper types.
type BadIndex = IndexStore<null, number>;
// @ts-expect-error Object keys are outside the portable key set.
distinctCount([{ id: 1 }]);

const retained = new Retained(new Box([1]), Choice.row([2]), [3]);
const rows = [[1]];
const holder = new Holder(rows);
holder.refresh(rows);
retained.setRow(rows);
retained.writeRow(rows);
// @ts-expect-error The generic payload is a snapshot.
retained.readBox().item[0] = 9;
// @ts-expect-error The inner row stays immutable.
holder.read()[0].push(9);
collectionKind(new Set([1]));
collectionKind(new Map([["one", 1]]));
collectionKind(list);
mutableKind(alias);
// @ts-expect-error The shared array overload has a separate entry point.
mutableKind(list);

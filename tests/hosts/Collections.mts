import { firstOr, listOf, mapOf } from "./Collections.mjs";
import type { Collection, List, ListIterator, Map } from "./Collections.mjs";

const list: List<number> = listOf(1, 2);
const first: number = firstOr(list, 0);
list.add(first);
const cursor: ListIterator<number> = list.iterator();
const collection: Collection<number> = list;
const item: number = collection.iterator().next();
const map: Map<string, number> = mapOf();
map.put("key", 42);
const value: number | null = map.get("key");
// @ts-expect-error The key type is part of the generic signature.
map.get(42);
// @ts-expect-error A collection constraint only guarantees iteration and size.
collection.add(3);

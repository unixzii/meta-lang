import { firstOr, mutableListOf, mutableMapOf } from "./Collections.mjs";
import type { List, MutableMap, Map } from "./Collections.mjs";

const list = mutableListOf(1, 2);
const read: List<number> = list;
const first: number = firstOr(read, 0);
list.add(first);
// @ts-expect-error A read-only interface must not provide a mutator.
read.add(3);
const writer: MutableMap<string, number> = mutableMapOf();
const reader: Map<string, number> = writer;
writer.put("key", 42);
const value: number | null = reader.get("key");
// @ts-expect-error The key type is part of the generic signature.
reader.get(42);

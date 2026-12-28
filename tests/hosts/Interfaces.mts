import { boundedRead } from "./Interfaces.mjs";
import type { Access, Slot } from "./Interfaces.mjs";

declare const shared: Slot<number, string>;
const read: Access<string, number> = shared;
const value: number = boundedRead(shared);
shared.set("value", value);
// @ts-expect-error The reader has no write capability.
read.set("value", 0);
// @ts-expect-error A number does not implement Access<string, number>.
boundedRead(1);

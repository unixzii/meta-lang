import { Sample, byteOr, mix, normalized } from "./Numbers.mjs";

const b: number = byteOr(null);
const gain: number = normalized(b);
const result: number = mix(new Sample(b, gain), 1);
// @ts-expect-error A byte is still a number at the JS boundary.
normalized("1");

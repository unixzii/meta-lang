import { extract, wide, unsigned, product, exact, reversed } from "./Parity.mjs";

const found: number = extract([0, 1]);
const big: bigint = unsigned(wide(1n));
const value: number | null = exact(product(4));
const text: string = reversed("👩‍💻");
// @ts-expect-error Meta 64-bit integers are bigint.
wide(1);
// @ts-expect-error Meta 32-bit integers are number.
product(1n);

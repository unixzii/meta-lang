import { Controller, Handler, apply, makeCounter, sendTo } from "./Closures.mjs";
import { NativeButton } from "./Host.mjs";

const controller = new Controller();
controller.bind(new NativeButton(), 2);
controller.onChange = value => value.toFixed(0);
controller.onChange = null;
const result: string = apply(1, value => value.toFixed(0));
const callback: () => number = makeCounter(0);
const sent: boolean = sendTo(controller)(callback());
new Handler(value => value + 1);
// @ts-expect-error Optional callbacks still need the correct input type.
controller.onChange = (value: string) => {};
// @ts-expect-error The handler must return a number.
new Handler(value => value.toString());

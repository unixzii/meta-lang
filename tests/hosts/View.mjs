import assert from "node:assert/strict";
import { NativeView } from "./Host.mjs";
import { MyView } from "./View.mjs";

const view = new MyView(7);
assert.ok(view instanceof NativeView);
view.dispatch(100);
view.setPadding(10);
view.dispatch(5);
view.setPadding(-1);
view.dispatch(9);
assert.deepEqual(view.events, [7, 100, 84, 5, 1, 9, 9]);
console.log("view", view.events.join(","));

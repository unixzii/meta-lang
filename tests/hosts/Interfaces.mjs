import assert from "node:assert/strict";
import { probe } from "./Interfaces.mjs";

assert.equal(probe(), 995);
console.log("interfaces", probe());

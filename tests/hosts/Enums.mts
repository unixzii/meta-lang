import { Problem, Result, State, describe, make } from "./Enums.mjs";

const pair: State<number> = State.pair(40, 2);
const state: Result<State<number>, Problem> = Result.ok(pair);
const error: Result<State<number>, Problem> = Result.err(Problem.response(500, "retry"));
describe(state);
describe(error);
const input = make(42);
if (input.tag === "ok" && input.value.tag === "page") {
    const cached: boolean = input.value.cached;
    const number: number = input.value.value1;
    // @ts-expect-error Associated values are immutable.
    input.value.index = number;
}
// @ts-expect-error A string cannot inhabit this specialization.
describe(Result.ok(State.loaded("wrong")));

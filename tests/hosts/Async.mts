import { Page, Source, consume, forward, launch, type Task } from "./Async.mjs";

const source = new Source();
const result: Promise<number> = consume(source);
const pending: Task<number> = launch(async () => await source.fetch());
const finished: Task<void> = new Page().update(() => pending.value());
const response = await forward(source).value();
if (response.tag === "ok") response.value.toFixed();
// @ts-expect-error Synchronous callbacks cannot stand in for async loaders.
new Page().update(() => 7);
// @ts-expect-error A task is a handle and does not expose Promise.then.
pending.then(() => {});
// @ts-expect-error Task cancellation is not part of this library.
finished.cancel();

// Test arrival order and polling cadence with a controlled clock. No
// stalled browser can cause the dial to reapply a POST or stack GETs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
const text = readFileSync(new URL("../room/dial_feed.js", import.meta.url), "utf8");
let now = 0,
    id = 0;
const timers = new Map();
const create = runInNewContext(text + "\ndialFeed", {
    AbortController,
    clearTimeout: (key) => timers.delete(key),
    setTimeout(callback, ms) {
        timers.set(++id, { at: now + ms, callback });
        return id;
    },
});
const calls = [],
    shown = [],
    errors = [];
const feed = create(
    (validator, signal) =>
        new Promise((resolve, reject) => {
            calls.push({ started: now, validator, signal, resolve, reject });
        }),
    (data) => shown.push(data.dial.serial),
    (error) => errors.push(error.message),
    () => now,
);
function frame(serial) {
    return { dial: { serial, version: String(serial) }, viewTag: "tag-" + serial };
}
function next(ms) {
    assert.equal(timers.size, 1);
    const [[key, job]] = timers;
    assert.equal(job.at - now, ms);
    now = job.at;
    timers.delete(key);
    const done = job.callback();
    assert.equal(timers.size, 0);
    return { ...calls.at(-1), done };
}
async function reply(request, ms, data) {
    now += ms;
    request.resolve(data);
    await request.done;
}

assert.ok(feed.full(frame(3)));
const one = next(80);
assert.equal(one.validator, "tag-3");
await reply(one, 30, frame(4));
const two = next(50);
assert.equal(two.validator, "tag-4");
feed.receipt(6);
feed.receipt(7);
assert.equal(timers.size, 0);
assert.equal(feed.full(frame(5)), false);
await reply(two, 110, frame(6));
assert.deepEqual(shown, [4]);
const after = next(0);
await reply(after, 30, frame(7));
assert.deepEqual(shown, [4, 7]);
assert.equal(feed.full(frame(6)), false);

const delayed = next(50);
assert.ok(feed.full(frame(9)));
await reply(delayed, 31, frame(8));
assert.deepEqual(shown, [4, 7]);
const newer = next(49);
assert.equal(newer.validator, "tag-9");
await reply(newer, 1400, null);
const stalled = next(0);
await reply(stalled, 20, null);
const quiet = next(220);
assert.equal(quiet.validator, "tag-9");
await reply(quiet, 10, null);
const idle = next(230);
assert.equal(idle.validator, "tag-9");
feed.stop();
assert.equal(idle.signal.aborted, true);
feed.receipt(10);
assert.equal(timers.size, 0);
assert.ok(feed.full(frame(1)));
const rebooted = next(80);
assert.equal(rebooted.validator, "tag-1");
await reply(idle, 5, frame(20));
assert.equal(timers.size, 0);
assert.deepEqual(shown, [4, 7]);
await reply(rebooted, 50, frame(2));
const failed = next(25); // 5 ms of stale work and 50 ms on the active read.
failed.reject(new Error("disconnect"));
await failed.done;
assert.deepEqual(errors, ["disconnect"]);
const retry = next(1500);
assert.equal(retry.validator, undefined);
await reply(retry, 15, frame(3));
assert.deepEqual(shown, [4, 7, 2, 3]);
feed.stop();
assert.equal(timers.size, 0);
console.log(
    "One dial read, 80 ms starts, 240 ms visible idle starts, ordered receipts, stale views, hidden stop and reconnect passed.",
);

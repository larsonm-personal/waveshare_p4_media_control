// Instrumented ESP-EMU images only. The normal build ignores both headers.
import assert from "node:assert/strict";
export async function sample(room, plain = false, artwork, baseline = false) {
    const board = room.board;
    const headers = { "X-Puck-Timing": "drain" };
    if (artwork) headers["X-Puck-Artwork"] = artwork;
    const start = board.serial.length;
    const result = await room.http("/api/state", null, headers);
    assert.equal(result.status, 200);
    if (plain) return { state: result.content, events: [] };
    await room.until(
        () => board.serial.slice(start).includes("PK-TIME end"),
        "instrumented build (-DPUCK_TIMING=ON)",
    );
    const text = board.serial.slice(start);
    const [, count, dropped] = text.match(/PK-TIME begin (\d+) (\d+)/);
    const heap = Object.fromEntries(
        Array.from(
            text.matchAll(/PK-MEM (\w+) (\d+) (\d+) (\d+) (\d+)/g),
            ([, area, free, largest, min, blocks]) => [
                area,
                { free: Number(free), largest: Number(largest), min: Number(min), blocks: Number(blocks) },
            ],
        ),
    );
    const stack = Object.fromEntries(
        Array.from(text.matchAll(/PK-STACK (\w+) (\d+)/g), ([, task, remaining]) => [
            task,
            Number(remaining),
        ]),
    );
    assert.ok(heap.byte?.largest && heap.internal?.largest && stack.web, "missing memory sample");
    // A baseline discards everything before the test starts, e.g. a
    // ninety-second expiry scenario. Every measured window must be complete.
    if (baseline) return { state: result.content, heap, stack };
    const events = Array.from(text.matchAll(/PK-T (\w+) (\d+) (\d+) (\d+)/g), ([, tag, us, span, value]) => ({
        tag,
        at: Number(us),
        span: Number(span),
        value: Number(value),
    }));
    assert.equal(Number(dropped), 0, "trace overflow");
    assert.equal(events.length, Number(count), "incomplete diagnostic log");
    events.sort((a, b) => a.at - b.at);
    // Exclude the dashboard and projection used to drain the probe.
    const until = events.findLast((e) => e.tag === "state").at;
    return { state: result.content, events: events.filter((e) => e.at < until), heap, stack };
}

// Each timing row includes count, median/p95/max hold and median/p95/max wait.
// Use the same units and labels in the load test and the real peer scenarios.
const durations = (events, name) => {
    const rows = events.filter((e) => e.tag === name);
    if (!rows.length) return undefined;
    const dist = (key) => {
        const values = rows.map((e) => e[key]).sort((a, b) => a - b);
        return [
            values[Math.floor(values.length / 2)],
            values[Math.ceil(values.length * 0.95) - 1],
            values.at(-1),
        ];
    };
    return [rows.length, ...dist("span"), ...dist("value")];
};
export function summarize(events) {
    return Object.fromEntries(
        [
            "tick",
            "input",
            "api",
            "work",
            "dial",
            "state",
            "display",
            "decision",
            "publish",
            "commands",
            "editor",
            "pages",
            "pageSend",
            "save",
            "localSave",
            "positionSave",
            "encodeWheel",
            "editCommit",
            "commit",
            "reload",
            "writeFiles",
            "history",
            "historyRead",
            "pair",
            "observe",
            "shown",
        ].map((name) => [name, durations(events, name)]),
    );
}

// Isolate slow controller work without forcing ordinary runs to collect traces.
export async function ownerWindow(room, label) {
    if (!process.argv.includes("--timing")) return undefined;
    const before = await sample(room, false, undefined, true);
    return async (...required) => {
        const { events, heap, stack } = await sample(room);
        const timing = summarize(events);
        for (const name of required) assert.ok(timing[name], label + " missing " + name);
        console.log(
            "sample",
            JSON.stringify({
                label,
                timing,
                heap,
                stack,
                blockDelta: heap.byte.blocks - before.heap.byte.blocks,
            }),
        );
    };
}

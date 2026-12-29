// Opt in with --timing on an isolated PUCK_TIMING emulator build. The
// guest timer, ESP-EMU clock and Node clock have different origins.
import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";
import { sample } from "./probe.mjs";

const enabled = process.argv.includes("--timing");
const delta = (first, next) => first && next && next.at - first.at;
const phases = ["turn", "down", "up", "input", "eligible", "dispatch", "worker", "complete", "delivery"];

export async function begin(room, label, port) {
    if (!enabled) return undefined;
    const before = await sample(room, false, undefined, true);
    const guest = () => room.chip.emulated_us();
    const at = guest();
    const wall = performance.now();
    const peer = [];
    return {
        seen(name) {
            peer.push([name, guest() - at, Number((performance.now() - wall).toFixed(3))]);
        },
        async finish(writes) {
            const { events, heap, stack } = await sample(room);
            const when = (tag) => events.find((e) => e.tag === tag);
            const origin = when("turn") ?? when("down") ?? when("input");
            assert.ok(origin, label + " has no captured input");
            const worker = when("worker");
            const last = events.findLast((e) => e.tag === "complete");
            const outgoing = events.filter(
                (e) =>
                    e.tag === "tx" &&
                    e.value >>> 16 === port &&
                    worker &&
                    e.at >= worker.at &&
                    (!last || e.at <= last.at),
            );
            const row = {
                label,
                port,
                writes,
                peer,
                phase: Object.fromEntries(phases.map((tag) => [tag, delta(origin, when(tag))])),
                shown: when("shown")?.span,
                worker: delta(worker, last),
                operations: events
                    .filter((e) => phases.includes(e.tag))
                    .map((e) => [e.tag, delta(origin, e)]),
                packets: outgoing.map((e) => [delta(origin, e), e.value & 65535]),
                bands: events
                    .filter((e) => e.tag === "band" && e.at >= origin.at)
                    .map((e) => delta(origin, e)),
                counts: Object.fromEntries(
                    [...phases, "tx", "observe"].map((tag) => [
                        tag,
                        events.filter((e) => e.tag === tag).length,
                    ]),
                ),
                tick: events.filter((e) => e.tag === "tick").map((e) => [e.span, e.value]),
                work: events
                    .filter((e) =>
                        [
                            "api",
                            "input",
                            "state",
                            "publish",
                            "save",
                            "positionSave",
                            "localSave",
                            "commit",
                            "reload",
                            "encodeWheel",
                            "editCommit",
                            "writeFiles",
                            "pair",
                            "observe",
                            "display",
                            "decision",
                        ].includes(e.tag),
                    )
                    .map((e) => [e.tag, delta(origin, e), e.span, e.value]),
                heap,
                stack,
                blockDelta: heap.byte.blocks - before.heap.byte.blocks,
            };
            console.log("device", JSON.stringify(row));
            if (writes) {
                assert.ok(outgoing.length, label + " missing outbound payload");
                assert.ok(row.phase.eligible <= row.phase.dispatch && row.phase.dispatch <= row.phase.worker);
            }
            return row;
        },
    };
}

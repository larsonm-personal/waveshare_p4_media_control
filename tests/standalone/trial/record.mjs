// One directory per process and guest boot. Never resume an old stream.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { appendFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export const seed = 0x504c4159;
export const targets = { cut: 3, smoke: 3, repeat: 34, overnight: Infinity };
export const overnightSeconds = 8 * 3600;
export const maxSamples = 16384;
export const counters = [
    "logins",
    "pairings",
    "saves",
    "cancels",
    "abandoned",
    "interruptions",
    "touches",
    "scenes",
];
export const heap = [
    "internalFree",
    "internalLargest",
    "internalLow",
    "internalBlocks",
    "psramFree",
    "psramLargest",
    "psramLow",
    "psramBlocks",
];
export const clocks = ["round", "seconds", "guestUs", "receiverAborts", "assistantAborts"];
export const columns = [...clocks, ...counters, ...heap];

export function digest(image) {
    return createHash("sha256").update(readFileSync(image)).digest("hex");
}

// Include the replay inputs and the loopback implementations, never generated identities.
export function fixtureVersion() {
    const hash = createHash("sha256");
    for (const file of [
        "endurance.mjs",
        "record.mjs",
        "capacity.mjs",
        "leases.mjs",
        "../board.mjs",
        "../receiver.mjs",
        "../receiver_cut.mjs",
        "../assistant.mjs",
        "../body.mjs",
        "../outage.mjs",
        "../tv.mjs",
        "../../../src/defaults/scenes.json",
    ]) {
        hash.update(readFileSync(new URL(file, import.meta.url), "utf8").replaceAll("\r\n", "\n"));
    }
    return hash.digest("hex");
}

function numbers(fields, values) {
    return Object.fromEntries(
        fields.map((key) => {
            const value = values[key];
            assert.ok(Number.isSafeInteger(value) && value >= 0, key);
            return [key, value];
        }),
    );
}

export function failure(error) {
    if (["ECONNRESET", "EPIPE", "ECONNREFUSED"].includes(error?.code)) return "peer lost";
    if (error?.code === "ERR_ASSERTION") return "assertion";
    if (error?.message?.startsWith("Timeout:")) return "timeout";
    return "runner error";
}

export function record(root, run, preset, image) {
    assert.match(run, /^[a-f0-9]{32}$/);
    assert.ok(Object.hasOwn(targets, preset));
    const stop =
        preset === "overnight"
            ? overnightSeconds + " host seconds plus current cycle"
            : targets[preset] + " cycles";
    const identity = { run, image: digest(image), fixture: fixtureVersion(), preset, seed };
    const dir = join(root, run);
    mkdirSync(root, { recursive: true });
    mkdirSync(dir);
    const file = join(dir, "summary.json");
    const samples = join(dir, "samples.jsonl");
    writeFileSync(samples, "");
    const summary = {
        case: "endurance",
        ...identity,
        stop,
        phase: "boot",
        lastCompleted: 0,
        status: "interrupted",
        reason: "no terminal record",
    };
    function save() {
        writeFileSync(file + ".tmp", JSON.stringify(summary, null, 2) + "\n");
        renameSync(file + ".tmp", file);
    }
    save();
    console.log("Evidence build/endurance/" + run + " until " + stop);
    return {
        update(trace, stats, reason) {
            if (summary.phase !== trace.phase) summary.previousPhase = summary.phase;
            Object.assign(summary, numbers(clocks, trace), numbers(counters, stats), { phase: trace.phase });
            if (reason) {
                summary.reason = reason;
                if (reason === "complete") summary.status = "passed";
                else if (["SIGINT", "SIGTERM"].includes(reason)) summary.status = "stopped";
                else if (reason !== "peer lost") summary.status = "failed";
            }
            save();
        },
        sample(trace, stats, values, capacity) {
            assert.equal(trace.round, summary.lastCompleted + 1);
            assert.ok(trace.round <= maxSamples, "evidence limit");
            const row = {
                ...identity,
                ...numbers(clocks, trace),
                ...numbers(counters, stats),
                ...numbers(heap, values),
            };
            appendFileSync(samples, JSON.stringify(row) + "\n");
            summary.lastCompleted = row.round;
            summary.firstWindow = capacity.baseline;
            summary.lastWindow = capacity.current;
            this.update(trace, stats);
            console.log(
                "Progress: cycle " + row.round + ", " + row.seconds + " s elapsed, stop after " + stop,
            );
        },
    };
}

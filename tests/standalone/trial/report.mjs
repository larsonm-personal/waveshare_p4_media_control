// Read a single run, even if its last write was interrupted. Only validated
// numeric values can enter the CSV. Never execute a command from a record.
import assert from "node:assert/strict";
import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import {
    columns,
    counters,
    digest,
    fixtureVersion,
    maxSamples,
    overnightSeconds,
    seed,
    targets,
} from "./record.mjs";

const memory = ["internalFree", "internalLargest", "psramFree", "psramLargest"];
function medianWindow(rows, start) {
    const window = rows.slice(start, start + 6);
    if (window.length !== 6) return undefined;
    return Object.fromEntries(
        memory.map((field) => {
            const sorted = window.map((row) => row[field]).sort((a, b) => a - b);
            return [field, Math.floor((sorted[2] + sorted[3]) / 2)];
        }),
    );
}

function totals(n, preset) {
    // The first cancellation is cycle two, then every third cycle.
    const cancels = Math.floor((n + 1) / 3);
    return {
        logins: 1 + 2 * n,
        pairings: 1 + (preset === "cut" ? Number(n >= 2) : Math.floor(n / 4)),
        saves: n - cancels,
        cancels,
        abandoned: n,
        interruptions: n,
        touches: 2 * n,
        scenes: n,
    };
}

function checkRow(row, summary, prior) {
    for (const key of ["run", "image", "fixture", "preset", "seed"])
        assert.equal(row[key], summary[key], "changed " + key);
    for (const key of columns) assert.ok(Number.isSafeInteger(row[key]) && row[key] >= 0, "invalid " + key);
    assert.equal(row.round, (prior?.round ?? 0) + 1, "missing or repeated cycle");
    assert.ok(row.round <= Math.min(maxSamples, targets[summary.preset]), "too many cycles");
    if (prior) {
        assert.ok(row.guestUs > prior.guestUs, "guest clock reset");
        for (const key of ["seconds", "receiverAborts", "assistantAborts"])
            assert.ok(row[key] >= prior[key], "reset " + key);
    }
    const expected = totals(row.round, summary.preset);
    for (const key of counters) assert.equal(row[key], expected[key], "invalid " + key);
    for (const key of memory) assert.ok(row[key] > 0, "empty " + key);
}

export function review(dir) {
    const summary = JSON.parse(readFileSync(join(dir, "summary.json"), "utf8"));
    assert.equal(summary.case, "endurance");
    assert.ok(["passed", "interrupted", "failed", "stopped"].includes(summary.status), "invalid status");
    assert.ok(Object.hasOwn(targets, summary.preset));
    assert.match(summary.run, /^[a-f0-9]{32}$/);
    for (const key of ["image", "fixture"]) assert.match(summary[key], /^[0-9a-f]{64}$/);
    assert.equal(summary.seed, seed);
    const rows = [];
    const file = join(dir, "samples.jsonl");
    assert.ok(statSync(file).size <= maxSamples * 1024, "oversized samples");
    const lines = readFileSync(file, "utf8").split("\n");
    const partial = lines.pop();
    let issue;
    for (const line of lines) {
        try {
            const row = JSON.parse(line);
            checkRow(row, summary, rows.at(-1));
            rows.push(row);
        } catch (error) {
            issue = error.code === "ERR_ASSERTION" ? error.message.split("\n")[0] : "malformed sample";
            break;
        }
    }
    if (partial) issue ??= "truncated sample";
    const n = rows.length;
    const firstWindow = medianWindow(rows, 4);
    // Ignore the four warmup rows and any trailing partial window.
    const complete = Math.floor((n - 4) / 6);
    const lastWindow = complete > 0 ? medianWindow(rows, 4 + 6 * (complete - 1)) : undefined;
    const last = rows.at(-1);
    let { status, reason } = summary;
    const marker = join(dir, "exit.txt");
    if (existsSync(marker)) {
        const exit = readFileSync(marker, "ascii");
        if (["cancelled", "external stop", "runner timeout"].includes(exit)) {
            status = "stopped";
            reason = exit;
        } else if (status === "passed" || reason === "no terminal record") {
            status = "failed";
            reason = "child error";
        }
    }
    try {
        assert.equal(summary.lastCompleted, n, "cycle count mismatch");
        assert.deepEqual(summary.firstWindow, firstWindow, "first window mismatch");
        assert.deepEqual(summary.lastWindow, lastWindow, "last window mismatch");
        if (last)
            assert.ok(
                summary.guestUs >= last.guestUs && summary.seconds >= last.seconds,
                "final clock reset",
            );
        if (status === "passed") {
            assert.equal(reason, "complete", "missing terminal reason");
            assert.equal(summary.phase, "shutdown", "missing shutdown");
            assert.equal(summary.round, n, "unfinished cycle");
            if (summary.preset === "overnight")
                assert.ok(n >= 22 && last.seconds >= overnightSeconds, "short run");
            else assert.equal(n, targets[summary.preset], "short run");
            for (const key of [...counters, "receiverAborts", "assistantAborts"])
                assert.equal(summary[key], last[key], "final " + key + " mismatch");
            if (summary.preset === "cut")
                assert.ok(last.receiverAborts === 1 && last.assistantAborts === 0, "missing receiver cut");
        }
    } catch (error) {
        issue ??= error.message.split("\n")[0];
    }
    if (issue && status === "passed") {
        status = "interrupted";
        reason = "inconsistent record";
    }
    return { summary, rows, status, reason, issue, firstWindow, lastWindow };
}

export function replayPreset(summary, image) {
    assert.ok(Object.hasOwn(targets, summary.preset) && summary.seed === seed, "input mismatch");
    assert.ok(summary.image === digest(image), "image mismatch");
    assert.ok(summary.fixture === fixtureVersion(), "fixture mismatch");
    return summary.preset;
}

export function csv(rows) {
    return [columns.join(","), ...rows.map((row) => columns.map((key) => row[key]).join(","))].join("\n");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
    const [dir, option, image] = process.argv.slice(2);
    assert.ok(
        dir && (!option || option === "--csv" || option === "--verify-image"),
        "report.mjs DIRECTORY [--csv | --verify-image IMAGE]",
    );
    const { summary, rows, status, reason, issue, firstWindow, lastWindow } = review(dir);
    if (option === "--csv") {
        console.log(csv(rows));
        if (status !== "passed") console.error(status, reason);
    } else {
        console.log(
            JSON.stringify(
                { ...summary, status, reason, issue, verifiedCycles: rows.length, firstWindow, lastWindow },
                null,
                2,
            ),
        );
        if (option === "--verify-image")
            console.log("Replay with --endurance " + replayPreset(summary, image));
    }
    if (issue) console.error(issue);
    if (status !== "passed" || issue) process.exitCode = 1;
}

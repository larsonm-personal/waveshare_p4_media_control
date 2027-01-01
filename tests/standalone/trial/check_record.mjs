import assert from "node:assert/strict";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { Capacity } from "./capacity.mjs";
import { fixedRepeat } from "./check_capacity.mjs";
import { record, failure } from "./record.mjs";
import { csv, review, replayPreset } from "./report.mjs";

const root = mkdtempSync(join(tmpdir(), "endurance-"));
const image = join(root, "test.bin");
writeFileSync(image, "private-fixture");
const read = (file) => readFileSync(file, "utf8");

// SOAK-07 cut replay, times rounded to seconds in the original transcript.
const cut = [
    [37, 28, 31506740, 3753],
    [57, 45, 31500412, 3781],
    [79, 61, 31498400, 3812],
];
function capture(run, preset, series) {
    const journal = record(root, run, preset, image);
    const capacity = new Capacity();
    const stats = {
        logins: 1,
        pairings: 1,
        saves: 0,
        cancels: 0,
        abandoned: 0,
        interruptions: 0,
        touches: 0,
        scenes: 0,
    };
    let trace;
    for (const [i, sample] of series.entries()) {
        const round = i + 1;
        const [seconds, guest, psramFree, psramBlocks] = cut[i] ?? [round * 30, round * 25, 0, 3800];
        trace = {
            round,
            phase: "sample",
            seconds,
            guestUs: guest * 1e6,
            receiverAborts: Number(preset === "cut" && round >= 2),
            assistantAborts: 0,
        };
        stats.logins += 2;
        if (preset === "cut" ? round === 2 : round % 4 === 0) stats.pairings++;
        if (round % 3 === 2) stats.cancels++;
        else stats.saves++;
        stats.abandoned++;
        stats.interruptions++;
        stats.scenes++;
        stats.touches += 2;
        const heap = {
            internalFree: 207759,
            internalLargest: 159744,
            internalLow: 182580,
            internalBlocks: 372,
            psramFree,
            psramLargest: 30932992,
            psramLow: round === 1 ? 31184724 : 31176308,
            psramBlocks,
            ...sample,
        };
        capacity.observe(heap);
        journal.sample(trace, stats, heap, capacity);
    }
    journal.update({ ...trace, phase: "shutdown" }, stats, "complete");
    return join(root, run);
}

try {
    const id = "a".repeat(32);
    const dir = capture(
        id,
        "cut",
        cut.map(() => ({})),
    );
    assert.throws(() => record(root, id, "cut", image), { code: "EEXIST" });
    const good = review(dir);
    assert.equal(good.status, "passed");
    assert.equal(good.summary.logins, 7);
    assert.equal(replayPreset(good.summary, image), "cut");
    assert.equal(csv(good.rows).split("\n").length, 4);
    // Even all expected samples cannot stand in for an exit record.
    const terminal = join(dir, "summary.json");
    for (const change of [
        { phase: "final checks" },
        { reason: "no terminal record" },
        { scenes: 2 },
        { guestUs: 1 },
    ]) {
        writeFileSync(terminal, JSON.stringify({ ...good.summary, ...change }));
        assert.equal(review(dir).status, "interrupted");
    }
    writeFileSync(terminal, JSON.stringify(good.summary));
    const file = join(dir, "samples.jsonl");
    const lines = read(file).trim().split("\n");
    assert.throws(() => replayPreset(good.summary, file), /image mismatch/);
    assert.throws(
        () => replayPreset({ ...good.summary, fixture: "0".repeat(64) }, image),
        /fixture mismatch/,
    );
    for (const [change, issue] of [
        [{ run: "b".repeat(32) }, /changed run/],
        [{ image: "0".repeat(64) }, /changed image/],
        [{ fixture: "0".repeat(64) }, /changed fixture/],
        [{ guestUs: 0 }, /guest clock reset/],
        [{ touches: 5 }, /invalid touches/],
    ]) {
        writeFileSync(
            file,
            lines.slice(0, 2).join("\n") + "\n" + JSON.stringify({ ...good.rows[2], ...change }) + "\n",
        );
        const report = review(dir);
        assert.match(report.issue, issue);
        assert.equal(report.status, "interrupted");
        assert.equal(report.rows.length, 2);
    }
    for (const tail of ["{", "broken\n", lines[2] + "\n", ""]) {
        writeFileSync(file, lines[0] + "\n" + tail);
        const report = review(dir);
        assert.equal(report.status, "interrupted");
        assert.equal(report.rows.length, 1);
        assert.ok(report.issue);
    }

    // Original short failure at display review, before the first sample.
    const stopped = "b".repeat(32);
    const recordDir = join(root, stopped);
    const journal = record(root, stopped, "smoke", image);
    const trace = {
        phase: "display review",
        round: 1,
        seconds: 10,
        guestUs: 7000000,
        receiverAborts: 0,
        assistantAborts: 0,
    };
    const stats = {
        logins: 2,
        pairings: 1,
        saves: 0,
        cancels: 0,
        abandoned: 0,
        interruptions: 0,
        touches: 0,
        scenes: 0,
    };
    journal.update({ ...trace, token: "private-fixture" }, stats);
    assert.equal(review(recordDir).status, "interrupted");
    journal.update(trace, stats, failure({ code: "ECONNRESET" }));
    assert.equal(review(recordDir).reason, "peer lost");
    assert.equal(review(recordDir).status, "interrupted");
    journal.update(trace, stats, failure({ code: "ERR_ASSERTION", message: "private-fixture" }));
    assert.equal(review(recordDir).status, "failed");
    assert.doesNotMatch(read(join(recordDir, "summary.json")), /private-fixture|test.bin/);
    writeFileSync(join(recordDir, "exit.txt"), "cancelled");
    assert.equal(review(recordDir).status, "stopped");

    const repeat = capture("c".repeat(32), "repeat", fixedRepeat);
    const full = review(repeat);
    assert.equal(full.status, "passed");
    assert.equal(full.firstWindow.psramFree, 31487328);
    assert.equal(full.lastWindow.psramFree, 31483474);
    assert.equal(full.summary.logins, 69);
    assert.equal(full.summary.cancels, 11);
    const prefix = capture("d".repeat(32), "repeat", fixedRepeat.slice(0, 15));
    const short = review(prefix);
    assert.equal(short.status, "interrupted");
    assert.equal(short.rows.length, 15);
    assert.deepEqual(short.firstWindow, short.lastWindow);
    const summary = join(repeat, "summary.json");
    for (const key of ["firstWindow", "lastWindow"]) {
        writeFileSync(summary, JSON.stringify({ ...full.summary, [key]: {} }));
        assert.equal(review(repeat).status, "interrupted");
    }
} finally {
    rmSync(root, { recursive: true, force: true });
}

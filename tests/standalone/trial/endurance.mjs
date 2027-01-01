// One throwaway ESP-EMU boot. Only the receiver, TV, HA and the radio
// notifications are simulated. HTTPS, flash, setup, controls and recovery
// all run on the puck. There is deliberately no real-network fallback.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { performance } from "node:perf_hooks";
import { assistant, token } from "../assistant.mjs";
import { openRoom, password } from "../board.mjs";
import { outage, inspect } from "../outage.mjs";
import { receiverCut } from "../receiver_cut.mjs";
import { receiver } from "../receiver.mjs";
import { television } from "../tv.mjs";
import { incomplete } from "./leases.mjs";
import { Capacity, sampleHeap } from "./capacity.mjs";
import "./check_capacity.mjs";
import { record, seed, failure, targets, overnightSeconds } from "./record.mjs";

const [folder, image, cert, key, preset, run] = process.argv.slice(2);
const evidence = record("build/endurance", run, preset, image);
const cycles = targets[preset];
const started = performance.now();
const elapsed = () => Math.floor((performance.now() - started) / 1000);
const duration = preset === "overnight" ? overnightSeconds : Infinity;
const stats = {
    logins: 0,
    pairings: 0,
    saves: 0,
    cancels: 0,
    abandoned: 0,
    interruptions: 0,
    touches: 0,
    scenes: 0,
};
const capacity = new Capacity();
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const cut = preset === "cut" ? await receiverCut(denon) : undefined;
const ha = await assistant();
ha.devices["switch.first"] = "on";
const peers = [outage(denon.server), outage(tv.server), outage(ha.server)];
const endpoints = new Map([
    ["192.0.2.10:8080", cut?.target ?? denon.target],
    ["192.0.2.20:3001", tv.target],
    ["192.0.2.12:8123", ha.target],
]);
const scenes = JSON.parse(readFileSync(new URL("../../../src/defaults/scenes.json", import.meta.url)));
for (const scene of scenes) delete scene.audio;
const drive = new Map([["scenes.jsonc", Buffer.from(JSON.stringify(scenes))]]);
const room = await openRoom(folder, image, {
    drive,
    route: (ip, port) => endpoints.get(ip + ":" + port),
});
const { board, api } = room;
let host = 2;
let round = 0;
let phase = "boot";
const trace = () => ({
    preset,
    seed,
    round,
    phase,
    receiverAborts: denon.state.incompleteBodies,
    assistantAborts: ha.control.incompleteBodies,
    seconds: elapsed(),
    guestUs: Math.floor(room.chip.emulated_us()),
    guestSeconds: Math.floor(room.chip.emulated_us() / 1000000),
});
function enter(next) {
    phase = next;
    evidence.update(trace(), stats);
}

// Fixture callbacks run outside the main try block. Record enough context
// to reproduce their failures and let Node terminate with the original error.
process.on("uncaughtExceptionMonitor", (error, origin) => {
    evidence.update(trace(), stats, failure(error));
    console.error("Stopped", JSON.stringify(trace()), origin, error?.code ?? error?.name);
});

for (const signal of ["SIGINT", "SIGTERM"]) {
    process.once(signal, () => {
        evidence.update(trace(), stats, signal);
        process.exit(1);
    });
}

async function login(client = api) {
    await client("login", { password });
    ++stats.logins;
}
async function unlock() {
    await room.advance(1100);
    await api("allow-pairing", { allow: true, password });
}

async function pair() {
    enter("pairing");
    if (!round) {
        await room.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
        const account = { origin: "http://192.0.2.12:8123", attempt: "trial" };
        await room.operation("switches", { ...account, allow_http: true, token });
        await room.operation("assign", {
            ...account,
            switches: { sub_a: "switch.first", sub_b: "switch.second" },
        });
    }
    await room.operation("denon", { host: "192.0.2.10", model: denon.state.model });
    ++stats.pairings;
}
const healthy = (v) =>
    v.readings.denon?.db === denon.state.db &&
    v.readings.tv?.buttons &&
    v.readings.home_assistant?.sub_a?.state === "on" &&
    v.readings.home_assistant?.sub_b?.state === "on";
const ready = () => inspect(room, "all equipment ready", healthy, 30000);
async function tap(x, y) {
    board.pointer({ x, y });
    board.pointer(null);
    await room.advance(510);
    ++stats.touches;
}

// A fresh subscription can arrive between a snapshot and page selection.
// Reopen only these local pages after a proven stale-version rejection.
// No command, gesture or ambiguous response is retried.
async function selectPage(page, client) {
    assert.ok(page === "scenes" || page === "settings");
    let { dial } = await api("dial");
    for (let i = 0; i < 4; ++i) {
        const { status, content } = await room.http(
            "/api/input",
            { page, version: dial.version },
            {},
            client,
        );
        if (status === 200) {
            assert.equal(content.dial.page, page);
            return dial.version;
        }
        assert.equal(status, 409);
        const newer = (await api("dial")).dial;
        assert.notEqual(newer.version, dial.version);
        dial = newer;
    }
    throw Error("Unstable page selection");
}

async function replaceReader() {
    enter("two browsers");
    const client = { cookie: "" };
    const other = (name, body, status) => api(name, body, status, client);
    await room.advance(1100);
    await login(other);
    assert.equal((await other("state")).pairing, false);
    await other("configuration", { action: "open", section: "display" }, 403);
    const version = await selectPage("settings", client);
    await api("input", { version, page: "scenes" }, 409);
    await other("logout", {});
    await other("state", undefined, 401);
}

async function edit(save) {
    enter("display review");
    const open = () => api("configuration", { action: "open", section: "display" });
    const { revision, data } = await open();
    const seconds = data.dark_after_seconds === 60 ? 120 : 60;
    const draft = JSON.stringify({ ...data, dark_after_seconds: seconds });
    const request = "enduranceTest" + round;
    const form = { section: "display", revision, request, draft };
    await api("configuration", { ...form, action: "preview" });
    const pending = await api("configuration", { ...form, action: "review" });
    assert.equal(pending.state, "waiting");
    await tap(save ? 316 : 150, 350);
    const outcome = await api("configuration", { request, action: "status" });
    assert.equal(outcome.state, save ? "saved" : "cancelled");
    assert.equal((await open()).data.dark_after_seconds, save ? seconds : data.dark_after_seconds);
    if (save) ++stats.saves;
    else ++stats.cancels;
}

async function service(index) {
    const name = ["denon", "tv", "home_assistant"][index];
    enter("outage " + name);
    const link = peers[index];
    if (cut && index === 0) {
        assert.equal(round, 2);
        assert.equal(stats.pairings, 2);
        assert.equal(stats.cancels, 1);
        cut.arm();
        await room.until(() => cut.incoming, "receiver accepted POST headers", 14000);
        assert.ok(!cut.incoming.destroyed && !cut.incoming.complete);
    }
    await link.stop();
    if (cut && index === 0) {
        await room.until(() => denon.state.incompleteBodies === 1, "receiver discarded POST", 3500);
        assert.ok(cut.incoming.destroyed && !cut.incoming.complete);
    }
    const v = await inspect(
        room,
        phase,
        (v) => {
            if (index === 2)
                return (
                    v.readings.home_assistant?.sub_a?.state === "unavailable" ||
                    Boolean(v.readings.home_assistant?.error)
                );
            return ["stale", "unavailable"].includes(v.health.devices[name]);
        },
        22000,
    );
    assert.equal(v.health.devices[index === 0 ? "tv" : "denon"], "reporting");
    const preview = await api("scene-preview/1");
    assert.equal(preview.id, "disc");
    await link.start();
    enter("recovery " + name);
    await ready();
}

async function disconnect() {
    enter("lost lease");
    const old = (await api("dial")).dial.version;
    const pending = await incomplete(room, host);
    ++stats.abandoned;
    const offset = board.serial.length;
    room.trial([0, 0, 0, 0, 0, 0]);
    await room.until(() => board.serial.slice(offset).includes("Trial lease 0 "), "drop station", 18000);
    const before = board.serial.length;
    host = host === 2 ? 3 : 2;
    const failures = round % 4 === 1 ? 1 : 0;
    room.trial([0, host, 0, 3, failures, 0]);
    enter("new lease");
    await room.until(() => board.serial.slice(before).includes("Webmin ready"), phase, 24000);
    room.address("192.0.2." + host);
    assert.ok(pending.destroyed, "abandoned request survived listener shutdown");
    await api("state", undefined, 401);
    await api("input", { version: old, page: "scenes" }, 401);
    await login();
    const fresh = await ready();
    assert.equal(fresh.pairing, false);
    ++stats.interruptions;
}

async function route() {
    enter("fresh touch");
    await selectPage("scenes");
    await room.advance(350);
    assert.equal((await api("dial")).dial.page, "scenes");
    const shield = denon.state.input === "BD";
    const id = shield ? "shield" : "disc";
    const plan = await api("scene-preview/" + (shield ? 2 : 1));
    assert.equal(plan.id, id);
    assert.deepEqual(denon.state.writes, []);
    const frame = board.frames;
    await tap(shield ? 336 : 127, 125);
    enter("scene " + id);
    const applied = await inspect(
        room,
        phase,
        (v) => v.dial.scene?.id === id && ["confirmed", "blocked"].includes(v.dial.scene.state),
        24000,
    );
    assert.equal(applied.dial.scene.state, "confirmed");
    assert.ok(applied.sceneResults.length <= 2);
    assert.equal(applied.sceneResults[0].state, "confirmed");
    assert.ok(board.frames > frame, "touch did not repaint");
    assert.equal(denon.state.input, shield ? "MPLAY" : "BD");
    assert.equal(denon.state.writes.length, 1);
    assert.ok(denon.state.writes[0].endsWith(shield ? "SIMPLAY" : "SIBD"));
    denon.state.writes.length = 0;
    ++stats.scenes;
}

function checkpoint() {
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(ha.writes, []);
    assert.deepEqual(tv.log.keys, []);
    for (const uri of tv.log.requests)
        assert.match(
            uri,
            /\/(getPointerInputSocket|getPowerState|getForegroundAppInfo|getExternalInputList|getSystemInfo|getSoundOutput|getSystemSettings)$/,
        );
    assert.equal(tv.log.approvals, 1);
    assert.doesNotMatch(board.serial, /OTA reset|Guru Meditation|abort\(\)|panic'ed|Task watchdog|CPU reset/);
    assert.ok(!board.serial.includes(token));
    // Bound host-side recording too. Check all commands before trimming.
    for (const log of [ha.traffic, ha.reads, tv.log.requests, tv.log.errors]) log.length = 0;
    board.serial = board.serial.slice(-2048);
}

try {
    console.log("Starting", JSON.stringify(trace()));
    await room.until(() => board.ready && board.serial.includes("Webmin ready"), "Webmin", 24000);
    await sampleHeap(room, 0);
    await login();
    await unlock();
    await pair();
    await ready();
    while (round < cycles && elapsed() < duration) {
        ++round;
        const guard = setTimeout(() => {
            evidence.update(trace(), stats, "stalled");
            console.error("Stalled", JSON.stringify(trace()));
            process.exit(1);
        }, 240000);
        enter("setup access");
        if (round > 1) await unlock();
        if (cut ? round === 2 : round % 4 === 0) await pair();
        await replaceReader();
        await edit((round + seed) % 3 !== 0);
        await ready();
        await service((round + seed) % 3);
        await disconnect();
        await route();
        enter("settle");
        await room.advance(1050);
        enter("sample");
        const sample = await sampleHeap(room, round);
        const stage = capacity.observe(sample);
        checkpoint();
        clearTimeout(guard);
        evidence.sample(trace(), stats, sample, capacity);
        console.log("Sample", JSON.stringify({ ...trace(), stage, ...sample }));
    }
    enter("final checks");
    const final = await ready();
    assert.equal(final.dial.scene?.state, "confirmed");
    assert.equal(stats.scenes, round);
    assert.equal(stats.interruptions, round);
    if (cut) {
        assert.equal(denon.state.incompleteBodies, 1);
        assert.equal(ha.control.incompleteBodies, 0);
        cut.close();
    } else if (preset !== "smoke") assert.ok(round >= 22);
    checkpoint();
    enter("shutdown");
    await room.stop();
    evidence.update(trace(), stats, "complete");
    console.log(
        "Passed",
        JSON.stringify({ ...trace(), ...stats, baseline: capacity.baseline, current: capacity.current }),
    );
} catch (e) {
    evidence.update(trace(), stats, failure(e));
    console.error("Stopped", JSON.stringify(trace()), e.stack.slice(0, 1200), board.serial.slice(-450));
    process.exit(1);
}
process.exit(0);

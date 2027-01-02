// A Webmin client and a person using the supplied remotes. No scene
// program, injected configuration, direct device writes or preset flash.
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { entropy, password } from "./board.mjs";
import { api, fingerprint, signOut, waitFor, commission } from "./virtual_client.mjs";
import { evening } from "../../desktop/firmware/host/evening.mjs";
import { virtualRoom } from "../../desktop/firmware/host/virtual.mjs";

const [folder, image] = process.argv.slice(2);
assert.ok(folder && image, "Provide the emulator directory and merged live image.");
const profile = mkdtempSync(join(tmpdir(), "evening-"));
process.env.LOCALAPPDATA = profile;
let room, ready;
async function boot() {
    signOut();
    const started = new Promise((resolve) => {
        ready = resolve;
    });
    const timer = setTimeout(() => ready("Boot timed out"), 45000);
    try {
        await room.boot();
        const error = await started;
        if (error) throw Error(error);
        await api("state", null, 401);
        await api("login", { password });
    } finally {
        clearTimeout(timer);
    }
}
let index = 0;
function step(id) {
    const [expected, title] = evening[index++];
    assert.equal(id, expected);
    console.log(index + "/" + evening.length, title);
}
async function scene(id, x, y, expected = "confirmed") {
    let { dial } = await api("dial");
    if (dial.page !== "scenes") dial = (await api("input", { page: "scenes", version: dial.version })).dial;
    const before = dial.scene?.run;
    const point = x + " " + y;
    await api("input", { version: dial.version, gesture: "touch " + point + " " + point });
    let last;
    await waitFor(id + " " + expected, async () => {
        const state = await api("state");
        const current = state.dial.scene;
        if (current?.step !== last) {
            if (current?.step) console.log("  Checking", current.step);
            last = current?.step;
        }
        if (current?.run === before) return false;
        if (current?.state === "blocked") {
            console.log("  Blocked", current.reason);
            assert.equal(expected, "blocked", current.reason);
        }
        return current?.id === id && current.state === expected;
    });
}
try {
    room = await virtualRoom({ folder, image, entropy }, (event) => {
        if (event.type === "error") ready(event.reason);
        if (event.type === "boot") ready(event.port ? null : "Missing Webmin listener");
    });
    const { devices } = room;
    const snapshot = () => devices.snapshot();
    step("factory");
    await boot();
    const first = fingerprint;
    const initial = await api("state");
    assert.equal(initial.connected.denon, false);
    await delay(1150);
    await api("allow-pairing", { allow: true, password });
    await commission(devices, step);
    const previous = (await api("state")).volumeLimit;
    assert.equal(previous.db, null);
    step("limit");
    await api("volume-limit", { previous, db: -30 });
    assert.equal((await api("state")).volumeLimit.db, -30);
    step("watch");
    await scene("shield", 336, 125);
    assert.deepEqual(snapshot().wiring.video, ["Shield", "Denon MPLAY", "HDMI 1", "TV"]);
    assert.equal(snapshot().assistant["switch.rack_a"], "on");
    assert.equal(snapshot().assistant["switch.sofa_b"], "on");
    // The first post-scene poll can invalidate Cast's captured route.
    // Reopen observation once, only while the same app and route are current.
    let reopened = false;
    async function watch() {
        await waitFor("Shield route", async () => {
            const { dial, readings: r } = await api("state");
            return (
                dial.castReady &&
                r.denon?.input === "MPLAY" &&
                r.shield?.app_id === "org.app" &&
                r.tv?.input_id === "HDMI_1"
            );
        });
        await api("cast", { action: "start" });
    }
    await watch();
    for (const [key, status] of [
        ["", "PAUSED"],
        ["play", "PLAYING"],
        ["pause", "PAUSED"],
    ]) {
        if (key) assert.ok(devices.press("cast", key));
        await waitFor("Cast " + status, async () => {
            const { cast, readings } = await api("state");
            if (!cast.active) {
                assert.ok(!reopened, cast.message);
                reopened = true;
                console.log("  Rechecking the Shield route before reopening Cast.");
                await watch();
                return false;
            }
            const media = readings.cast?.playback;
            return media?.state === status && (key !== "" || media.position_ms === 42125);
        });
        console.log("  Cast", status);
    }
    await api("cast", { action: "stop" });
    step("standby");
    const from = snapshot().commands.at(-1)?.sequence ?? 0;
    const sessions = snapshot().shield.sessions;
    async function selectShield(power, hint) {
        await scene("shield", 336, 125);
        const { dial, sceneResults } = await api("state");
        const [last] = sceneResults;
        assert.equal(last.run, dial.scene.run);
        assert.equal(last.shieldAtFinish, power);
        const skipped = last.skippedCount ? last.reason : "";
        assert.equal(dial.scene.hint ?? "", [hint, skipped].filter(Boolean).join(". "));
        const selected = dial.output.findLastIndex((line) => line.includes("Selected Shield"));
        assert.ok(selected >= 0);
        assert.ok(dial.output.slice(selected).some((line) => line.includes("Shield route confirmed")));
        assert.equal(snapshot().denon.input, "MPLAY");
    }
    await selectShield("on", "");
    assert.ok(devices.press("shield", "power"));
    await waitFor("sleep", async () => (await api("state")).readings.shield?.on === false);
    await selectShield("off", "Wake Shield");
    assert.equal(snapshot().shield.sessions, sessions);
    await devices.setOnline("shield", false);
    await waitFor("no player report", async () =>
        (await api("state")).dial.scene?.hint?.startsWith("Check Shield"),
    );
    await selectShield("unknown", "Check Shield");
    await devices.setOnline("shield", true);
    await waitFor("sleep restored", async () =>
        (await api("state")).dial.scene?.hint?.startsWith("Wake Shield"),
    );
    assert.equal(snapshot().shield.on, false);
    assert.ok(devices.press("shield", "power"));
    await waitFor("awake", async () => (await api("state")).readings.shield?.on === true);
    const after = await api("state");
    assert.doesNotMatch(after.dial.scene.hint ?? "", /Wake Shield|Check Shield/);
    assert.deepEqual(
        after.sceneResults.map((card) => card.shieldAtFinish),
        ["unknown", "off"],
    );
    const history = await api("scene-history");
    const confirmations = history.events.filter(
        (row) => row.event === "scene_sample" && row.data.phase === "ready",
    );
    assert.deepEqual(
        confirmations.slice(-3).map((row) => row.data.shield),
        ["on", "off", "unknown"],
    );
    assert.doesNotMatch(JSON.stringify(history), /org\.app|switch\.rack_a|192\.0\.2\./);
    assert.deepEqual(
        snapshot().commands.filter((c) => c.sequence > from),
        [],
    );
    console.log("  Confirmed the same route awake, asleep and offline without any equipment writes.");
    step("override");
    assert.ok(devices.press("denon", "disc"));
    await waitFor("manual Blu-ray", async () => (await api("state")).readings.denon?.input === "BD");
    step("app");
    await devices.setOnline("tv", false);
    assert.ok(devices.press("tv", "home"));
    assert.ok(devices.press("denon", "returnAudio"));
    await devices.setOnline("tv", true);
    await waitFor("fresh TV app after reconnect", async () => {
        const { tv, denon } = (await api("state")).readings;
        return tv?.app_id === "com.webos.app.home" && !tv.stale && !tv.error && denon?.input === "TV";
    });
    assert.deepEqual(snapshot().wiring.video, ["TV app", "TV"]);
    assert.deepEqual(snapshot().wiring.audio, ["TV", "HDMI 1 eARC", "Denon TV"]);
    step("phone");
    assert.ok(devices.press("tv", "power"));
    await waitFor("TV standby", async () => (await api("state")).readings.tv?.on === false);
    await scene("phone", 336, 336);
    assert.deepEqual(snapshot().wiring.audio, ["Phone", "Bluetooth", "Denon BT"]);
    step("restart");
    await boot();
    assert.equal(fingerprint, first);
    await delay(1150);
    await api("allow-pairing", { allow: true, password });
    await waitFor("saved links", async () => {
        const { volumeLimit, readings: r } = await api("state");
        assert.equal(volumeLimit.db, -30);
        return (
            r.denon?.input === "BT" &&
            r.home_assistant?.sub_a?.state === "on" &&
            r.home_assistant?.sub_b?.state === "on" &&
            r.shield?.app_id &&
            r.tv?.on === false
        );
    });
    step("block");
    const start = snapshot().commands.at(-1)?.sequence ?? 0;
    assert.ok(devices.fault("assistant", "switch.rack_a"));
    await scene("off", 233, 233, "blocked");
    assert.equal(snapshot().assistant["switch.rack_a"], "on");
    assert.ok(snapshot().denon.on);
    assert.ok(
        !snapshot().commands.some((c) => c.sequence > start && c.name === "denon" && c.action === "power"),
    );
    step("recover");
    assert.ok(devices.fault("assistant", "unstick"));
    await scene("off", 233, 233);
    const end = snapshot();
    const shutdown = end.commands.filter((c) => c.sequence > start);
    const standby = shutdown.find((c) => c.name === "denon" && c.action === "power");
    assert.ok(standby, "Missing receiver standby");
    for (const outlet of ["switch.rack_a", "switch.sofa_b"]) {
        const off = shutdown.findLast((c) => c.name === "assistant" && c.action === outlet + " off");
        assert.ok(off && off.sequence < standby.sequence, "Expected outlet off before standby: " + outlet);
    }
    assert.equal(end.assistant["switch.rack_a"], "off");
    assert.equal(end.assistant["switch.sofa_b"], "off");
    assert.equal(end.denon.on, false);
    assert.equal(index, evening.length);
    console.log("Evening passed.");
} finally {
    await room?.close();
    rmSync(profile, { recursive: true, force: true });
}

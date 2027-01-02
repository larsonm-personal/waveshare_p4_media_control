// P4 scene transitions over real HTTP, WSS and HA service requests to fixtures.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { password, openRoom } from "./board.mjs";
import { television } from "./tv.mjs";
import { receiver } from "./receiver.mjs";
import { captureActions } from "./capture.mjs";
import { assistant, token } from "./assistant.mjs";
import { inspect } from "./outage.mjs";
import { controls } from "../../desktop/firmware/host/controls.mjs";
import { ownerWindow } from "../migration/probe.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const ha = await assistant();
const drive = new Map();
const endpoints = {
    "192.0.2.20:3001": tv.target,
    "192.0.2.10:8080": denon.target,
    "192.0.2.12:8123": ha.target,
};
const route = (host, port) => endpoints[host + ":" + port];
const scenes = JSON.parse(readFileSync(new URL("../../src/defaults/scenes.json", import.meta.url)));
// Exercise the actual route and outlet plan independently of audio codec support.
for (const row of scenes) delete row.audio;
drive.set("scenes.jsonc", Buffer.from(JSON.stringify(scenes)));
let s;
async function boot(saved) {
    s = await openRoom(folder, image, { drive, saved, route });
    await s.until(() => s.board.serial.includes("Webmin ready"), "boot");
    await s.api("login", { password });
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
}
async function ready() {
    for (let i = 0; i < 25; ++i) {
        const view = await s.api("state");
        if (
            view.readings.denon?.on &&
            view.readings.tv?.on &&
            view.readings.home_assistant?.sub_a?.state === ha.devices["switch.first"] &&
            view.readings.home_assistant?.sub_b?.state === "on"
        )
            return;
        await s.advance(180);
    }
    throw Error("Devices unavailable");
}
async function previewScenes() {
    const display = async () => (await s.api("dial")).dial;
    const tap = async (x, y) => {
        s.board.pointer({ x, y });
        s.board.pointer(null);
        await s.advance(450);
        return display();
    };
    const before = await s.api("state");
    assert.equal(before.dial.page, "scenes");
    assert.deepEqual(
        before.scenes.map((t) => t.id),
        ["off", "disc", "shield", "roku", "phone"],
    );
    let plan = await s.api("scene-preview/1");
    // The TV may have joined after the last receiver read. The two
    // reports must agree on the current power cycle before routing.
    for (let i = 0; i < 18 && plan.steps.find((row) => row.name === "Receiver input").need === "Check"; ++i) {
        assert.ok(
            plan.conditionalGuard ||
                plan.steps.find((row) => row.name === "Receiver power").need === "Matches",
        );
        await s.advance(230);
        plan = await s.api("scene-preview/1");
    }
    assert.ok(!plan.steps.some((row) => row.stage === "power guard"));
    assert.equal(plan.id, "disc");
    assert.equal(plan.revision, before.sceneRevision);
    assert.equal(plan.steps.find((row) => row.name === "Receiver input").need, "Matches");
    assert.ok(
        plan.steps.some((row) => row.name === "Plug A" && row.need === "Change" && row.settleMs === 3000),
    );
    assert.ok(plan.steps.some((row) => row.name === "Plug B" && row.need === "Matches"));
    const off = await s.api("scene-preview/0");
    assert.equal(off.quietMs, 3000);
    assert.equal(off.steps.filter((row) => row.name === "Plug A").length, 1);
    assert.ok(off.steps.some((row) => row.name === "TV power" && row.need === "Unavailable"));
    assert.ok(!JSON.stringify([plan, off]).includes(token));
    await s.api("scene-preview/5", undefined, 404);
    assert.equal((await tap(204, 411)).page, "scene-preview");
    const list = await display();
    const detail = await tap(233, 203);
    assert.equal(detail.page, "scene-preview");
    assert.notEqual(detail.revision, list.revision);
    s.board.turn(-5);
    await s.advance(350);
    assert.ok((await display()).row > 0);
    assert.equal((await tap(233, 411)).page, "scene-preview");
    assert.equal((await tap(233, 411)).page, "scenes");
    await s.api("input", { version: list.version, gesture: "touch 233 203 233 203" }, 409);
    assert.ok(!(await display()).scene);
    assert.equal(denon.state.writes.length + tv.log.keys.length + ha.writes.length, 0);
    assert.equal((await s.api("scene-history")).events.length, 0);
    console.log("Read-only Webmin, local touch, scroll and Back left every device unchanged.");
}
async function recordingAfter(count) {
    for (let i = 0; i < 20; ++i) {
        const { denonRecording } = await s.api("state");
        if (denonRecording.count > count) return denonRecording.count;
        await s.advance(100);
    }
    throw Error("Receiver recording stopped advancing");
}
async function page() {
    const view = await s.api("dial");
    if (view.dial.page === "scenes") return view;
    return s.api("input", { page: "scenes", version: view.dial.version });
}
async function choose(x, y) {
    const view = await page();
    return s.api("input", { version: view.dial.version, gesture: `touch ${x} ${y} ${x} ${y}` });
}

// No AV target or credentials. Ten optional steps include the same lamp
// twice. A short result must say how much was skipped and claim no match.
async function skippedScene() {
    const room = JSON.parse(readFileSync(new URL("../../src/defaults/room.json", import.meta.url)));
    room.scene_worker = { max_attempts: 1, timeout_ms: 350 };
    const set = {};
    for (let n = 1; n <= 9; ++n) {
        room.switches["lamp_" + n] = { label: "Lamp " + n, via: "home_assistant", feedback: "state" };
        set["lamp_" + n] = "on";
    }
    room.subscenes.entry = { label: "Entry", required: false, set: { lamp_1: "on" } };
    room.subscenes.lights = { label: "Lights", required: false, set };
    const test = {
        id: "disc",
        label: "Evening lights",
        receiver: "leave",
        tv: "leave",
        playback: "disc",
        before: ["entry"],
        after_route: ["lights"],
    };
    const files = new Map([
        ["room.jsonc", Buffer.from(JSON.stringify(room))],
        ["scenes.jsonc", Buffer.from(JSON.stringify([test, ...scenes.slice(1)]))],
    ]);
    s = await openRoom(folder, image, { drive: files });
    await s.until(() => s.board.serial.includes("Webmin ready"), "lamp setup");
    await s.api("login", { password });
    await page();
    await s.advance(350);
    await choose(127, 127);
    const result = await inspect(s, "optional lights", (v) => v.sceneResults.length > 0, 16000);
    const [card] = result.sceneResults;
    assert.equal(card.label, test.label);
    assert.equal(card.state, "partial");
    assert.equal(card.matchedCount, 0);
    assert.equal(card.skippedCount, 10);
    assert.equal(card.skipped.length, 8);
    assert.deepEqual(card.skipped.slice(0, 2), ["Lamp 1 (before route)", "Lamp 1 (after route)"]);
    assert.equal(card.comparison, undefined);
    assert.equal(card.reason, "All steps skipped");
    assert.equal(result.dial.scene.hint, card.reason);
    console.log("Ten skipped steps retained both uses of a lamp without claiming confirmation.");
}

async function confirm(id) {
    let view;
    for (let i = 0; i < 42; ++i) {
        view = await s.api("state");
        const scene = view.dial.scene;
        if (scene?.state === "blocked") break;
        if (scene?.state === "confirmed" && scene.id === id) return;
        await s.advance(280);
    }
    console.error(view.dial.scene, view.dial.output.slice(-8));
    throw Error("Did not confirm " + id);
}
try {
    await boot();
    // Navigate before pairing. The first readings and input lists change
    // the controls version while they arrive, even on the network page.
    await page();
    await s.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await s.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const auth = { origin: "http://192.0.2.12:8123", attempt: "test", allow_http: true, token };
    await s.operation("switches", auth);
    const links = {
        origin: auth.origin,
        attempt: auth.attempt,
        switches: { sub_a: "switch.first", sub_b: "switch.second" },
    };
    await s.operation("check-links", links);
    await s.operation("assign", links);
    await ready();
    await previewScenes();
    const capture = captureActions(s);
    await capture("start");
    // Starting capture requests a fresh reading. Let the first sample commit
    // before touching a scene. Never replay a rejected browser gesture.
    const initialSamples = await recordingAfter(0);
    const history = await ownerWindow(s, "scene-pending");
    // Wait for the refreshed equipment controls to settle. Require two
    // unchanged observations before sending the first scene gesture.
    const stable = async () => {
        let last = (await s.api("dial")).dial.version;
        for (let i = 0; i < 12; ++i) {
            await s.advance(120);
            const { dial } = await s.api("dial");
            if (last === dial.version) return;
            last = dial.version;
        }
        throw Error("Scene controls did not stabilize");
    };
    await stable();
    assert.equal((await s.api("dial")).dial.page, "scenes");
    ha.control.hold = true;
    await choose(127, 127);
    await s.until(() => ha.control.release, "first outlet request", 12000);
    const send = ha.traffic.indexOf("write switch.first");
    assert.ok(send > 0);
    assert.equal(ha.traffic[send - 1], "read switch.first", "Scene skipped its targeted guard");
    if (history) {
        const snapshot = await s.api("scene-history");
        assert.ok(snapshot.events.length > 0 && snapshot.events.length <= 96);
        assert.ok(!JSON.stringify(snapshot).includes(token));
        await history("history", "historyRead");
    }
    // While the scene waits for an outlet, operate the receiver's own
    // remote. Its normal poll must see the change without a puck write.
    const physical = controls({ denon, channels: ha.devices, music: {}, cast: { control: {} } });
    assert.ok(physical.press("denon", "mute"));
    const changed = await inspect(s, "receiver remote during pending scene", (v) => v.readings.denon?.muted);
    assert.equal(changed.dial.scene.state, "pending");
    assert.equal(denon.state.writes.length, 0);
    physical.press("denon", "mute");
    physical.close();
    console.log("A receiver remote override reached the pending scene by ordinary polling.");
    const first = await page();
    assert.equal((await s.api("scene-preview/2")).replaces, true);
    assert.equal((await s.api("scene-preview/1")).title, "Already running");
    const repeated = await choose(127, 127);
    assert.equal(repeated.dial.scene.run, first.dial.scene.run, "Repeated touch restarted the scene");
    const cancel = await page();
    assert.equal(cancel.dial.scene.state, "pending");
    const { pages, revision } = await s.api("buttons");
    const artifacts = structuredClone([...drive].map(([name, contents]) => [name, [...contents]]));
    [pages.home.left, pages.home.right] = [pages.home.right, pages.home.left];
    const preview = await s.api("buttons", { action: "preview", revision, draft: JSON.stringify(pages) });
    assert.equal(preview.Home.length, 1);
    assert.equal((await page()).dial.scene.state, "pending");
    assert.equal(ha.traffic.filter((line) => line.startsWith("write ")).length, 1);
    assert.equal(denon.state.writes.length, 0);
    assert.equal(tv.log.keys.length, 0);
    assert.deepEqual(
        [...drive].map(([name, contents]) => [name, [...contents]]),
        artifacts,
    );
    const stop = { gesture: "touch 233 233 233 233", version: cancel.dial.version };
    const after = await s.api("input", stop);
    assert.ok(!after.dial.scene);
    const cancelled = (await s.api("state")).sceneResults[0];
    assert.equal(cancelled.state, "cancelled");
    assert.equal(cancelled.unconfirmed, "Plug A");
    assert.ok(cancelled.matched.includes("Denon input"));
    assert.ok(!JSON.stringify(cancelled).includes("switch.first"));
    await s.api("input", stop, 409);
    // Keep HA blocked while exercising unrelated input and observation.
    const { dial } = await s.api("state");
    const reads = denon.state.reads;
    await s.api("input", {
        version: dial.version,
        handset: "tv",
        revision: dial.handsets.revision,
        x: 240,
        y: 518,
    });
    await s.until(() => tv.log.keys.length === 1, "LG Up during HA delay", 2200);
    assert.equal(tv.log.keys[0], "type:button\nname:UP\n\n");
    // Wait for the single key receipt to publish its next input version.
    let actual;
    for (let i = 0; i < 12; ++i) {
        actual = await s.api("state");
        if (actual.dial.output.some((line) => line.includes("API sent"))) break;
        await s.advance(90);
    }
    assert.ok(actual.dial.output.some((line) => line.includes("API sent")));
    await s.api("input", { page: "settings", version: actual.dial.version });
    await s.advance(220);
    const beforeScroll = Buffer.from(s.board.pixels);
    s.board.turn(-5);
    await s.advance(360);
    assert.ok(!beforeScroll.equals(s.board.pixels), "Settings stopped scrolling while HA was waiting");
    await s.api("refresh", {});
    await s.until(() => denon.state.reads > reads, "receiver poll while HA was waiting", 3500);
    await recordingAfter(initialSamples);
    assert.equal((await capture("finish")).phase, "ready");
    assert.ok((await capture("download")).text.length);
    await capture("discard");
    assert.equal(ha.devices["switch.first"], "off");
    console.log("LG, receiver recording, Webmin and local scrolling continued during a stalled HA write.");
    ha.control.hold = false;
    ha.control.release();
    await s.advance(880);
    assert.equal(ha.writes.length, 1);
    assert.equal(ha.devices["switch.first"], "on");
    assert.equal(denon.state.writes.length, 0);
    console.log("Cancel accepted while a switch was in flight. No further actions followed.");
    await choose(336, 125);
    await confirm("shield");
    assert.equal(denon.state.input, "MPLAY");
    await choose(127, 127);
    await confirm("disc");
    assert.equal(denon.state.input, "BD");
    assert.equal(ha.writes.length, 1);
    assert.equal(denon.state.writes.length, 2);
    console.log("Disc and Shield shared active outlets without a power cycle.");
    const readsBeforeOverride = denon.state.reads;
    denon.state.input = "MPLAY";
    await s.api("refresh", {});
    await s.until(() => denon.state.reads > readsBeforeOverride, "manual source change", 3500);
    await s.advance(840);
    const override = await s.api("state");
    assert.ok(!override.dial.scene, "A completed scene hid a manual input change");
    const [discResult, shieldResult] = override.sceneResults;
    assert.equal(discResult.state, "confirmed");
    assert.equal(discResult.skippedCount, 0);
    assert.deepEqual(discResult.skipped, []);
    assert.equal(discResult.comparison.state, "changed");
    assert.match(discResult.comparison.detail, /Blu-ray.*Media Player/);
    assert.doesNotMatch(JSON.stringify(discResult), /CEC|remote|switch\.first|192\./i);
    assert.equal(shieldResult.label, "Shield");
    assert.ok(!shieldResult.comparison);
    assert.equal(
        (await s.api("scene-preview/2")).steps.find((step) => step.name === "Receiver input").need,
        "Matches",
    );
    assert.equal(denon.state.writes.length, 2);
    assert.equal(ha.writes.length, 1);
    console.log(
        "Scene operations",
        JSON.stringify({
            cancelled: 1,
            outletWrites: ha.writes.length,
            outletReads: ha.traffic.filter((line) => line.startsWith("read ")).length,
            receiverWrites: denon.state.writes.length,
            receiverReads: denon.state.reads,
        }),
    );
    // The history is rendered here, well after the original readings and
    // route names changed. Keep the order and public fields of each event.
    const log = await s.api("scene-history");
    assert.equal(log.dropped, 0);
    assert.ok(!JSON.stringify(log).includes(token));
    const records = (type) => log.events.filter((row) => row.event === type).map((row) => row.data);
    const decisions = records("scene_sample");
    assert.deepEqual(
        decisions.filter((row) => row.phase === "request").map((row) => row.subject),
        ["switch", "denon_input", "denon_input"],
    );
    const guards = decisions.find((row) => row.subject === "switch" && row.phase === "request");
    assert.equal(guards.switch, 1);
    assert.equal(guards.goal, "on");
    assert.deepEqual(guards.switches, ["off", "on"]);
    assert.ok(decisions.every((row) => ["match", "different", "unknown"].includes(row.denon_input)));
    assert.ok(decisions.every((row) => !("tv_input" in row)));
    assert.ok(decisions.some((row) => row.denon_input === "different"));
    assert.equal(decisions.at(-1).denon_input, "match");
    assert.deepEqual(
        records("scene_action").map((row) => row.device),
        ["home_assistant", "denon", "denon"],
    );
    assert.deepEqual(records("scene_change"), [{ subject: "denon_input", observed: "different" }]);
    assert.deepEqual((await s.api("scene-history")).events, log.events);
    const saved = s.flash;
    await s.stop();
    ha.devices["switch.first"] = "off";
    await boot(saved);
    await ready();
    assert.equal(denon.state.writes.length, 2);
    assert.equal(ha.writes.length, 1);
    assert.equal(tv.log.approvals, 1);
    assert.ok(!JSON.stringify(await s.api("scene-history")).includes(token));
    assert.deepEqual((await s.api("state")).sceneResults, []);
    console.log("A restart restored all three credentials without running any scene.");
    // A prior off reading would normally allow this scene to turn the
    // outlet on. The targeted guard must supersede it, even on failure.
    await page();
    await stable();
    const failed = { id: "switch.first", status: 503, count: 0 };
    ha.control.failedRead = failed;
    // Keep the currently selected MPLAY input. No route change is needed.
    assert.equal(denon.state.input, "MPLAY");
    await choose(336, 125);
    await s.until(() => failed.count > 0, "failed scene guard");
    const blocked = await inspect(s, "blocked scene", (v) => v.dial.scene?.state === "blocked", 24000);
    assert.equal(blocked.readings.home_assistant.sub_b.state, "on");
    assert.equal(blocked.health.devices.home_assistant, "reporting");
    const switches = Object.fromEntries(blocked.health.switches.map((s) => [s.label, s.state]));
    assert.equal(switches["Plug A"], "unavailable");
    assert.equal(switches["Plug B"], "on");
    assert.equal(blocked.sceneResults[0].step, "Plug A");
    assert.ok(["partial", "uncertain"].includes(blocked.sceneResults[0].state));
    assert.ok(blocked.sceneResults[0].next);
    assert.ok(!JSON.stringify(blocked.sceneResults).includes(token));
    assert.equal(ha.writes.length, 1);
    delete ha.control.failedRead;
    await s.advance(11000);
    await ready();
    assert.equal(ha.devices["switch.first"], "off");
    assert.equal(ha.writes.length, 1);
    assert.equal(denon.state.writes.length, 2);
    console.log("A failed outlet guard blocked the scene. Recovery did not replay it.");
    await s.stop();
    await skippedScene();
    await s.stop();
    process.exit(0);
} catch (e) {
    console.error(e.stack, s?.board.serial.slice(-1330), ha.writes, denon.state.writes);
    process.exit(1);
}

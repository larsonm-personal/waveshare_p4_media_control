// Reproduce the order of Webmin updates. The dashboard has a slower
// cadence than the dial and a scene read can outlive the open dialog.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { setImmediate } from "node:timers/promises";
import { runInNewContext } from "node:vm";
import { node, roomElements } from "./room_dom.mjs";

const { el, show, write } = roomElements();
el("dialPreview").querySelector = node;
for (const name of ["Input", "App", "Mode", "Audio", "Video", "Codecs"])
    el("play" + name).parentElement = node();
const current = {
    watch: { active: true },
    connected: { shield: true },
    readings: { cast: { playback: { state: "PAUSED" } } },
    checked: {},
    cast: { active: true },
    scenes: [
        { id: "off", slot: 0, label: "All off" },
        { id: "disc", slot: 1, label: "Disc" },
    ],
    sceneRevision: "first",
    pairing: false,
};
const calls = [];
const source = ["readings", "live", "setup", "scene_preview"]
    .map((name) => readFileSync(new URL("../room/" + name + ".js", import.meta.url), "utf8"))
    .join("\n;\n");
const { presentReadings, showDial, preview } = runInNewContext(
    source + "\n;({presentReadings, showDial, preview:bindPreview()})",
    {
        AbortController,
        clearTimeout,
        window: { addEventListener() {} },
        document: { createElement: node },
        bindEditor() {},
        dialPreview: () => ({ live() {} }),
        presentRecording() {},
        current,
        el,
        show,
        write,
        report: write,
        api(path, body, signal) {
            const wait = Promise.withResolvers();
            calls.push({ path, body, signal, reply: wait.resolve });
            return wait.promise;
        },
    },
);

function frame(nowPlaying, casting = true) {
    const dial = { colors: {}, page: "home", version: "one", castReady: casting, casting, nowPlaying };
    showDial({ ...current, dial });
    current.dial = dial;
}

showDial({ ...current, dial: { colors: {}, page: "home", version: "dark", screenDark: true } });
assert.equal(el("dialPage").textContent, "Screen off");
assert.match(el("instructions").textContent, /first tap sends no command/);
const paused = { player: "Shield", state: "Paused", elapsed: 42, duration: 125, keys: ["toggle"] };
frame(paused);
assert.equal(el("dialPage").textContent, "home");
assert.doesNotMatch(el("instructions").textContent, /wake it/);
presentReadings(current);
assert.equal(el("playState").textContent, "Cast paused");
assert.equal(el("playTime").textContent, "0:42 / 2:05");
assert.equal(el("castState").textContent, "Cast subtitle tracks unknown.");
presentReadings({ ...current, clock: "waiting" });
assert.equal(el("clockWarning").hidden, false);
assert.match(el("clockWarning").textContent, /time server/);
assert.equal(el("shieldTime").textContent, "");
presentReadings({ ...current, clock: "retrying" });
assert.match(el("clockWarning").textContent, /Retrying/);
presentReadings({ ...current, clock: "set", checked: { shield: 1798675200 } });
assert.equal(el("clockWarning").hidden, true);
assert.match(el("shieldTime").textContent, /^Read /);
// A saved link on a cold start cannot establish what is on screen.
const paired = { ...current, connected: { tv: true, shield: true } };
const tv = { on: true, input_id: "HDMI_2", input_label: "HDMI 2" };
presentReadings({ ...paired, watch: { active: false } });
for (const name of ["tv", "shield"]) {
    assert.equal(el(name + "State").textContent, "Paired");
    assert.equal(el(name + "Detail").textContent, "Updates paused.");
}
presentReadings({
    ...paired,
    readings: { tv: { ...tv, app_id: "shared.app", input_unresolved: true } },
});
assert.equal(el("tvDetail").textContent, "shared.app | Input unconfirmed");
presentReadings({ ...paired, readings: { tv } });
assert.match(el("tvDetail").textContent, /HDMI_2/);
assert.equal(el("shieldDetail").textContent, "Waiting for a reading.");
presentReadings({ ...paired, readings: { tv, shield: { on: true, app_id: "org.new" } } });
assert.equal(el("shieldDetail").textContent, "org.new");
presentReadings({ ...paired, readings: { tv: { stale: true }, shield: { error: "Offline" } } });
assert.equal(el("tvState").textContent, "Expired");
assert.doesNotMatch(el("tvDetail").textContent, /HDMI/);
assert.equal(el("shieldDetail").textContent, "Offline");
presentReadings(current);
assert.equal(el("tvDetail").textContent, "Waiting for pairing");
assert.equal(el("shieldDetail").textContent, "Waiting for a reading.");

current.readings.shield = { on: true, app_id: "org.app", buttons: false };
frame({ ...paused, keys: [] });
assert.equal(el("shieldRemote").hidden, true);
assert.equal(el("shieldToggle").disabled, true);
assert.equal(el("playState").textContent, "Cast paused");
current.readings.shield = { on: true, buttons: true };
frame({ ...paused, keys: [] });
assert.equal(el("shieldRemote").hidden, false);
assert.equal(el("shieldToggle").disabled, true);
current.readings.shield.app_id = "org.app";
frame(paused);
assert.equal(el("shieldToggle").disabled, false);
for (const [listed, selected, expected] of [
    [0, null, "no subtitle tracks"],
    [2, null, "Selection unknown"],
    [2, 1, "1 selected"],
    [2, 0, "0 selected"],
]) {
    current.readings.cast.playback.captions = { listed, selected };
    frame({ ...paused, app: "org.app" });
    assert.ok(el("castState").textContent.includes(expected));
}
frame({ ...paused, app: "org.new" });
assert.ok(el("castState").hidden);
// Do not let the older dashboard tell the user playback is still paused.
frame({ ...paused, app: "org.app", state: "Playing", elapsed: 74 });
assert.equal(el("playState").textContent, "Cast playing");
assert.equal(el("playTime").textContent, "1:14 / 2:05");
assert.doesNotMatch(el("castState").textContent, /paused/i);
assert.ok(el("castState").hidden);
frame({ ...paused, app: "org.app", video: "2160p HDR10", codecs: "avc1" });
assert.equal(el("playVideo").textContent, "2160p HDR10");
frame({ player: "Phone", input: "BT", audio: "PCM", keys: [] }, false);
assert.equal(el("playAudio").textContent, "PCM");
assert.equal(el("playState").textContent, "");
for (const field of ["App", "Video", "Codecs"]) {
    assert.equal(el("play" + field).textContent, "");
    assert.ok(el("play" + field).parentElement.hidden);
}
for (const id of ["playTimeline", "transport", "castPanel"]) assert.ok(el(id).hidden, id);
frame({ player: "Disc", keys: [] }, false);
assert.equal(el("playerName").textContent, "Disc");
assert.equal(el("playState").textContent, "");
for (const id of ["playTimeline", "transport", "castPanel"]) assert.ok(el(id).hidden, id);
console.log("A new dial frame retired the older Cast status, timeline and keys.");

function answer(index, slot, version, title) {
    calls[index].reply({
        revision: "first",
        id: current.scenes[slot].id,
        slot,
        version,
        title,
        detail: "Checked",
        steps: [{ stage: "route", name: "Receiver", target: "Disc", need: "Matches" }],
    });
    return setImmediate();
}

el("openPreview").onclick();
const picker = el("previewTarget");
assert.equal(picker.value, "disc");
picker.value = "off";
picker.onchange();
assert.ok(calls[0].signal.aborted);
await answer(1, 0, "one", "Current");
await answer(0, 1, "one", "Earlier target");
assert.ok(el("scenePreview").open);
assert.match(el("previewStatus").text, /Current/);
assert.match(el("previewSteps").text, /Receiver/);

// Hold a refresh, then replace the room version with the dialog open.
preview.update(true);
current.dial.version = "two";
preview.update(false);
assert.ok(calls[2].signal.aborted);
assert.equal(el("previewSteps").children.length, 0);
await answer(2, 0, "one", "Earlier room");
assert.doesNotMatch(el("previewStatus").text, /Earlier room/);
await answer(3, 0, "two", "Updated");
assert.match(el("previewStatus").text, /Updated/);
preview.update(true);
current.pairing = true;
preview.update(false);
assert.ok(calls[4].signal.aborted);
await answer(4, 0, "two", "Expired");
assert.equal(el("scenePreview").open, false);
assert.equal(el("previewSteps").children.length, 0);
assert.deepEqual(
    calls.map((c) => c.path),
    [1, 0, 0, 0, 0].map((slot) => "scene-preview/" + slot),
);
assert.ok(calls.every((c) => c.body === undefined));

current.sceneResults = [
    {
        label: "Evening lights",
        reason: "All steps skipped",
        state: "partial",
        skipped: Array.from({ length: 8 }, (_, i) => "Lamp " + (i + 1)),
        skippedCount: 10,
        next: "Check the switches.",
    },
];
preview.update(true);
assert.match(el("sceneResultHeading").text, /Evening lights \| All steps skipped/);
assert.match(el("sceneResultCards").text, /Lamp 8 and 2 more/);
current.sceneResults[0] = {
    label: "Shield",
    state: "confirmed",
    reason: "Confirmed",
    shieldAtFinish: "off",
};
preview.update(true);
assert.match(el("sceneResultCards").text, /Shield at completion \| asleep/);
current.sceneResults.unshift({
    label: "Shield",
    state: "partial",
    reason: "Finished with skips",
    shieldAtFinish: "unknown",
    next: "Check the sound settings.",
});
preview.update(true);
assert.match(el("sceneResultCards").text, /no power report.*Check the sound settings.*asleep/s);
current.sceneResults = [];
preview.update(true);
assert.ok(el("sceneResults").hidden);
assert.equal(el("sceneResultCards").children.length, 0);
assert.equal(calls.length, 5);
console.log("Only the latest preview appeared. Results counted hidden steps without a command.");

// Wiring shares the preview request but never sends an input or a setup write.
current.pairing = false;
current.connected = { denon: true, tv: true, shield: true };
current.scenes.push({ id: "phone", slot: 2, label: "Music" });
current.readings = {
    denon: { on: true, input: "Blu-ray", db: -42.5, muted: true },
    tv: { on: true, input_id: "HDMI 1", input_label: "AVR", model: "Test TV", sound_output: "external_arc" },
    shield: { on: true, app_id: "old.app", stale: true },
};
current.health = {
    devices: { denon: "reporting", tv: "reporting", shield: "stale", home_assistant: "reporting" },
    switches: [
        { label: "Plug", state: "off" },
        { label: "Plug", state: "on" },
    ],
};
const wiringRows = (id) =>
    el(id)
        .children.map((row) => row.textContent)
        .join(" ");
function route(slot, input, player) {
    calls.at(-1).reply({
        ...current.scenes[slot],
        revision: "first",
        version: current.dial.version,
        route: {
            input,
            player,
            receiver: "on",
            tv: "on",
            tvInput: "HDMI 1",
            switches: [{ slot: 1, on: true, stage: "after routing", required: true }],
        },
    });
    return setImmediate();
}
el("openWiring").onclick();
await route(1, "Blu-ray", "disc");
assert.match(wiringRows("wiringTarget"), /Blu-ray.*HDMI 1/);
assert.match(wiringRows("wiringLive"), /HDMI 1.*Shield . Expired/);
assert.doesNotMatch(wiringRows("wiringLive"), /old.app/);
assert.match(
    wiringRows("wiringOutlets"),
    /Role 1 . Plug . Target none . Now off.*Role 2 . Plug . Target on after routing . Now on/,
);
assert.match(
    wiringRows("wiringLive"),
    /Main zone . On . Blu-ray . -42\.5 dB \(37\.5 on the 0-98 scale\) . Muted/,
);
assert.match(wiringRows("wiringLive"), /HDMI 1 .* AVR .* Sound out external_arc .* Test TV/);

// An ambiguous port must not keep the last cable label beside the app.
Object.assign(current.readings.tv, { input_unresolved: true, app_id: "shared.app" });
Object.assign(current.readings.denon, { muted: false, db: 0 });
preview.update(true);
assert.match(wiringRows("wiringLive"), /Input unconfirmed .* App shared.app .* Sound out external_arc/);
assert.doesNotMatch(wiringRows("wiringLive"), /HDMI 1|AVR/);
assert.match(wiringRows("wiringLive"), /0 dB \(80 on the 0-98 scale\) .* Unmuted/);

current.watch.active = false;
preview.update(true);
assert.match(wiringRows("wiringLive"), /Main zone . Updates paused .*TV . Updates paused/);
assert.doesNotMatch(wiringRows("wiringLive"), /Blu-ray|dB|shared.app|external_arc|Test TV/);
current.watch.active = true;
current.readings.expired_inputs = { tv: true };
current.readings.denon.on = false;
preview.update(true);
assert.match(wiringRows("wiringLive"), /Main zone . Standby .*TV . Expired/);
assert.doesNotMatch(wiringRows("wiringLive"), /Blu-ray|dB|muted|shared.app|external_arc|Test TV/);
delete current.readings.expired_inputs;
current.readings.denon = { on: true, input: "Blu-ray" };
preview.update(true);
assert.match(wiringRows("wiringLive"), /Blu-ray .* Level unknown .* Mute unknown/);
assert.doesNotMatch(wiringRows("wiringLive"), /dB|Unmuted/);
el("wiringObservation").value = "Unclear";
const staleRead = el("wiringRead").onclick();
const staleRequest = calls.at(-1);
picker.value = "phone";
picker.onchange();
assert.ok(staleRequest.signal.aborted);
assert.equal(el("wiringObservation").value, "");
await route(2, "Bluetooth", "phone");
const freshRead = el("wiringRead").onclick();
calls.at(-1).reply({
    checked: 0,
    scenes: [
        {},
        { label: "Music", input: "Bluetooth", reported: { source: "BT", label: "Shared", hdmi_port: 0 } },
    ],
});
await freshRead;
staleRequest.reply({
    checked: 10,
    scenes: [{ label: "Disc", input: "Blu-ray", reported: { source: "BD", label: "Shared", hdmi_port: 3 } }],
});
await staleRead;
assert.match(el("wiringAssignment").textContent, /Puck time unavailable.*BT . Shared . No HDMI assigned/);
current.readings.tv = { on: true, app_id: "built.in" };
current.health.devices.denon = "unavailable";
current.health.devices.home_assistant = "unavailable";
current.health.switches[0].state = current.health.switches[1].state = "unavailable";
preview.update(true);
assert.match(wiringRows("wiringLive"), /unavailable.*App built.in .* Sound output unknown/);
assert.doesNotMatch(wiringRows("wiringLive"), /Blu-ray|HDMI 1/);
assert.match(wiringRows("wiringOutlets"), /Now unavailable/);
current.sceneRevision = "replacement";
preview.update(true);
assert.equal(el("scenePreview").open, false);
assert.equal(el("wiringAssignment").textContent, "");
assert.equal(wiringRows("wiringOutlets"), "");
assert.deepEqual(
    calls.slice(5).map((c) => c.path),
    ["scene-preview/1", "scene-inputs", "scene-preview/2", "scene-inputs"],
);
console.log("Wiring stayed read-only across similar channels, stale readings and delayed input lists.");

// Run the real request, abort and session handling with a transport that
// deliberately delivers replies even after cancellation.
{
    const elements = roomElements();
    const get = (id) => Object.assign(elements.el(id), { addEventListener() {} });
    const pending = [];
    const files = [];
    const stub = () => node();
    let reloads = 0;
    const page = {
        document: {
            documentElement: { dataset: {} },
            getElementById: get,
            querySelectorAll: () => [],
            addEventListener() {},
            createElement: () => ({
                ...node(),
                click() {
                    files.push(this.download);
                },
            }),
        },
        fetch: (path, options) =>
            new Promise((resolve) => {
                pending.push({
                    path,
                    options,
                    reply: (data, status = 200) =>
                        resolve({ status, ok: status === 200, json: async () => data }),
                });
            }),
        AbortController,
        Blob,
        URL,
        clearTimeout,
        setTimeout: () => 0,
        location: { reload: () => ++reloads },
        bindGuide: stub,
        bindIrLearning: stub,
        bindPreview: stub,
        setupRoutes: stub,
        setupRemoteEditor: stub,
        setupHandsets: stub,
        setupEnrollment: stub,
        setupInputs: stub,
        setupRecording: stub,
        dialFeed: () => ({ stop() {} }),
        suspendDial() {},
    };
    const script = readFileSync(new URL("../room/room.js", import.meta.url), "utf8");
    runInNewContext(script, page);
    assert.equal(pending.shift().path, "/api/state");
    const open = () => get("openRecovery").onclick();
    const data = {
        uptimeMs: 100,
        overwritten: 7,
        listenerRetries: 2,
        events: [
            { ms: 1, source: "Wi-Fi", state: "offline" },
            { ms: 90, source: "Wi-Fi", state: "online" },
        ],
        workers: [],
    };
    open();
    get("closeRecovery").onclick();
    assert.ok(pending[0].options.signal.aborted);
    open();
    pending[1].reply(data);
    await setImmediate();
    pending[0].reply({}, 401);
    await setImmediate();
    assert.equal(reloads, 0);
    assert.match(
        get("recoveryEvents")
            .children.map((item) => item.textContent)
            .join(),
        /online.*offline/,
    );
    assert.match(get("recoveryStatus").text, /lost: 7/);
    await Promise.all([get("downloadRecovery").onclick(), pending[2].reply(data)]);
    assert.deepEqual(files, ["recovery.local.json"]);
    const late = get("downloadRecovery").onclick();
    page.waitForState(0);
    pending[3].reply(data);
    await late;
    assert.equal(files.length, 1);
    assert.equal(get("recoveryEvents").children.length, 0);
    assert.equal(get("recoveryStatus").textContent, "");
    assert.equal(pending.length, 4);
    for (const { path, options } of pending) {
        assert.equal(path, "/api/recovery");
        assert.equal(options.method, undefined);
        assert.equal(options.cache, "no-store");
    }

    // Advance the browser deadline directly. The response can be lost
    // after the puck acts. Neither kind of POST may be replayed.
    for (const [action, ms] of [
        ["firmware-image", 25000],
        ["input", 6000],
    ]) {
        const timers = [];
        const fresh = { ...page, setTimeout: () => 0 };
        runInNewContext(script, fresh);
        fresh.setTimeout = (callback, delay) => {
            timers.push({ callback, delay });
        };
        const before = pending.length;
        const write = fresh.request(action, {});
        assert.equal(timers[0].delay, ms);
        assert.equal(pending[before].options.method, "POST");
        timers[0].callback();
        await assert.rejects(write, /did not reply/);
        assert.ok(pending[before].options.signal.aborted);
        pending[before].reply({});
        await setImmediate();
        assert.equal(pending.length, before + 1);
        assert.equal(timers.length, action === "input" ? 2 : 1);
        if (action === "input") {
            timers[1].callback();
            assert.equal(pending.at(-1).path, "/api/state");
            assert.equal(pending.at(-1).options.method, undefined);
        }
    }
}

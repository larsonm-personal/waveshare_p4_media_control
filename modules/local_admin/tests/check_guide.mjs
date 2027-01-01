// Run the shipped room guide without a real browser. Track the information
// it displays, the requests it issues and when a response loses its scope.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { setImmediate } from "node:timers/promises";
import { node, roomElements } from "./room_dom.mjs";

const { el, show, write } = roomElements();

const selected = { denon: true, tv: false, shield: false, home_assistant: false };
const current = {
    guide: { mode: "resume", revision: "visit-1", selected, devices: { denon: "reporting" } },
    watch: { active: true },
    pairing: true,
    connected: { denon: true },
    readings: { tv: { on: true } },
    volumeLimit: { db: null },
};
const checks = [];
const makeScene = (label, inputRow) => ({ label, inputRow, input: label, required: [], optional: [] });
const report = {
    devices: current.guide.devices,
    revision: "visit-1",
    switches: [
        { label: "Sub", state: "unassigned", required: true },
        { label: "Lamp", state: "blocked", guard: true },
    ],
    scenes: [
        { ...makeScene("GAME", 0), required: [0], optional: [1] },
        makeScene("AUX", 1),
        makeScene("BD", 2),
    ],
};
const sources = {
    scenes: [
        { label: "GAME", reported: { visible: false, hdmi_port: 0 } },
        { label: "AUX", reported: { visible: null, label: "<spare>", hdmi_port: 2 } },
        { label: "BD" },
    ],
};
let pending;
const api = async (name, form) => {
    checks.push(name);
    if (name === "scene-inputs") return sources;
    assert.equal(name, "guide");
    assert.equal(form.action, "check");
    assert.equal(form.revision, current.guide.revision);
    return pending?.promise ?? report;
};
const source = ["guide_report", "guide"]
    .map((file) => readFileSync(new URL("../room/" + file + ".js", import.meta.url), "utf8"))
    .join("\n");
const guide = runInNewContext(source + "\nbindGuide()", {
    document: { createElement: node, createComment: node },
    el,
    api,
    current,
    write,
    report: write,
    withSetup: (open) => open(),
    pairingPending: () => false,
    show,
});
current.health = {
    devices: { denon: "reporting", home_assistant: "reporting", tv: "paused", shield: "missing" },
    switches: [
        { label: "<reading light>", state: "unavailable" },
        { label: "Fan", state: "on" },
    ],
    cast: "ended",
};
current.denonRecording = { heos: { health: "observing" } };
guide.update(current);
el("equipmentHealth").open = true;
el("equipmentHealth").ontoggle();
const summary = el("healthDevices");
const more = el("healthExtras");
assert.match(summary.text, /Resume room updates/);
assert.match(more.text, /<reading light> unavailable/);
assert.match(more.text, /Fan on/);
assert.match(more.text, /HEOS Watching/);
assert.match(more.text, /Cast Observation stopped/);
const receiver = summary.children[0];
current.health.devices.denon = "stale";
delete current.health.cast;
delete current.denonRecording;
guide.update(current);
assert.equal(receiver, summary.children[0]);
assert.equal(summary.children.length, 4);
assert.match(summary.text, /reading expired/);
assert.doesNotMatch(more.text, /HEOS|Cast/);
assert.deepEqual(checks, []);
el("equipmentHealth").open = false;
const output = el("guideReport");
el("openGuide").onclick();
assert.equal(el("guideTitle").text, "Make it your room");
el("guideNext").onclick();
await setImmediate();
assert.match(output.text, /Required switch needs attention. Check Sub/);
assert.match(output.text, /Optional switch unavailable. Check Lamp/);
assert.match(output.text, /checked before a power change/);
assert.match(output.text, /GAME not checked/);
assert.deepEqual(checks, ["guide"]);
await el("guideRead").onclick();
assert.match(output.text, /GAME is hidden/);
assert.match(output.text, /no HDMI assigned/);
assert.match(output.text, /Visibility unknown for AUX/);
assert.match(output.text, /<spare> \/ HDMI 2/);
assert.match(output.text, /BD is missing/);
assert.match(el("guideResult").text, /2 scenes need attention/);
current.guide.devices.denon = "stale";
guide.update(current);
assert.equal(output.text.trim(), "");
assert.match(el("guideResult").text, /Check again/);
await el("guideCheck").onclick();
assert.match(output.text, /last reading expired/);
pending = Promise.withResolvers();
const changed = el("guideCheck").onclick();
current.readings.tv.on = false;
guide.update(current);
pending.resolve(report);
await changed;
assert.equal(output.text.trim(), "");
assert.match(el("guideNotice").text, /room changed/);
pending = Promise.withResolvers();
const locked = el("guideCheck").onclick();
current.pairing = false;
current.guide = { mode: "resume" };
guide.update(current);
pending.resolve(report);
await locked;
assert.equal(output.text.trim(), "");
assert.equal(el("guideTitle").text, "Setup is locked");
assert.equal(el("guideNav").hidden, true);
assert.equal(el("guideUnlock").hidden, false);
assert.deepEqual(checks, ["guide", "scene-inputs", "guide", "guide", "guide", "guide"]);

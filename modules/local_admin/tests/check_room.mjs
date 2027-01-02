// Exercise form writes on the same object handed back by the JSON editor.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { roomElements } from "./room_dom.mjs";

const read = (path) => readFileSync(new URL("../../../" + path, import.meta.url), "utf8");
// A rejected sample leaves the same comparison step available for retry.
{
    let readAudio, saved;
    const times = [];
    const controls = {
        audioRead: {},
        audioReset: {},
        audioSave: {},
        audioRows: {
            replaceChildren() {},
            insertRow: () => ({ append() {}, insertCell: () => ({}) }),
        },
    };
    let signal = 100;
    runInNewContext(
        read("modules/local_admin/room/comparison.js") + "\n" + read("modules/local_admin/room/audio.js"),
        {
            el: (id) => controls[id],
            document: { createElement: () => ({}) },
            action: (_id, _output, _wait, task) => (readAudio = task),
            write() {},
            show() {},
            report() {},
            saveFile: (_name, text) => (saved = JSON.parse(text)),
            api(route, body) {
                assert.equal(route, "denon-audio");
                times.push(body.after_ms);
                if (signal <= body.after_ms) throw Error("Wait for receiver");
                return {
                    signal_ms: signal,
                    settings: {
                        channels: { value: ["FL", "FR"] },
                        dynamic_eq: { value: signal === 200 },
                        sound: signal === 200 ? { issue: "Not reported" } : { value: "Stereo" },
                    },
                };
            },
        },
    );
    await readAudio();
    await assert.rejects(readAudio(), /Wait for receiver/);
    assert.equal(controls.audioRead.textContent, "Read change");
    signal = 200;
    await readAudio();
    await assert.rejects(readAudio(), /Wait for receiver/);
    assert.equal(controls.audioRead.textContent, "Check restore");
    signal = 300;
    assert.equal(await readAudio(), "Dynamic EQ changed and returned to the original reading.");
    controls.audioSave.onclick();
    assert.deepEqual(
        saved.readings.map((row) => row.signal_ms),
        [100, 200, 300],
    );
    assert.deepEqual(saved.readings[1].settings.sound, { issue: "Not reported" });
    assert.equal(saved.readings[2].settings.dynamic_eq.value, false);
    controls.audioReset.onclick();
    await readAudio();
    assert.deepEqual(times, [undefined, 100, 100, 200, 200, undefined]);
    console.log("Audio comparisons required fresh diagnostics and kept the current step on retry.");
}

// The timeline must distinguish incoming audio from the receiver's processing.
{
    function element() {
        return {
            children: [],
            get childElementCount() {
                return this.children.length;
            },
            replaceChildren() {
                this.children = [];
            },
            append(...items) {
                this.children.push(...items);
            },
            setAttribute() {},
        };
    }
    const rows = element();
    const review = runInNewContext(
        read("modules/local_admin/room/setup.js") +
            "\n" +
            read("modules/local_admin/room/readings.js") +
            "\n" +
            read("modules/local_admin/room/recording.js") +
            "\nreview",
        {
            document: { createElement: element },
            el: (id) => (id === "recordingRows" ? rows : {}),
            show() {},
        },
    );
    review(read("denon.example.jsonl"));
    function fields(reading) {
        const panel = rows.children[2 * reading - 1].children[0].children[0];
        return Object.fromEntries(
            panel.children.map(({ children: [label, value] }) => [label.textContent, value.textContent]),
        );
    }
    assert.deepEqual(fields(1), {});
    assert.equal(fields(3)["Listening mode"], "Stereo");
    assert.deepEqual(fields(5), { "Listening mode": "Dolby Surround" });
    const movie = fields(6);
    assert.equal(movie["Input codec"], "Dolby Digital");
    assert.equal(movie["Input channels"], "LFE, FL, C, FR, SL, SR");
    assert.equal(movie["Range in"], "HDR10");
    assert.equal(movie["Range out"], "SDR");
    const stereo = fields(9);
    assert.equal(stereo["Listening mode"], movie["Listening mode"]);
    assert.equal(stereo["Input codec"], "PCM");
    assert.equal(stereo["Sample rate"], "48 kHz");
    assert.equal(stereo["Input channels"], "FL, FR");
    assert.equal(stereo["Range in"], undefined);
    assert.equal(stereo["Range out"], undefined);
    assert.equal(fields(3)["HDMI in"], "1080p");
    assert.equal(fields(3)["HDMI out"], "2160p");
    assert.deepEqual(fields(10), {});
    assert.equal(fields(12)["HDMI in"], undefined);
    function note(index, text) {
        const [, field, result] = rows.children[2 * index - 1].children[0].children;
        field.value = text;
        field.oninput();
        return result.textContent;
    }
    assert.equal(note(1, "INFO on=off | db=-45"), "on matches / db unavailable");
    assert.equal(
        note(3, "INFO channels=FR,fl | rate=48 kHz | muted=OFF | db=-45.0"),
        "channels matches / rate matches / muted matches / db matches",
    );
    assert.equal(
        note(5, "INFO codec=Dolby Surround | sound=Dolby Surround"),
        "codec unavailable / sound matches",
    );
    assert.equal(
        note(6, "INFO hdr_in=HDR10 | hdr_out=HDR10"),
        "hdr_in matches / hdr_out differs (receiver SDR)",
    );
    assert.equal(
        note(9, "INFO codec=Dolby Digital | hdr_in=HDR10"),
        "codec differs (receiver PCM) / hdr_in unavailable",
    );
    assert.equal(note(10, "INFO on=off | muted=off"), "on unavailable / muted unavailable");
    assert.equal(note(11, "INFO muted=off"), "muted unavailable");
    assert.equal(note(4, "INFO level=33.5 | muted=off"), "level matches / muted matches");
    assert.equal(note(7, "INFO muted=on | level=34"), "muted matches / level differs (receiver 33.5)");
    assert.match(rows.children[12].children[2].textContent, /-46.5 dB .*33.5 .*Muted/);
    assert.equal(note(11, "INFO level=33.5 | muted=off"), "level matches / muted unavailable");
    for (const n of [1, 10, 13]) assert.equal(note(n, "INFO level=35"), "level unavailable");
    for (const value of ["-1", "98.5", "35.25", "3e1", "0x10", "Infinity"])
        assert.match(note(4, "INFO level=" + value), /0-98/);
    assert.match(note(4, "INFO level=33.5 | db=-46.5"), /one volume scale/);
    assert.match(note(4, "INFO DB=-46.5 | LEVEL=33.5"), /one volume scale/);
    assert.match(note(3, "INFO DB=-45 | db=0"), /once/);
    assert.match(note(3, "INFO muted=no"), /on or off/);
    assert.match(note(3, "INFO db=0x10"), /number/);
    assert.match(note(3, "INFO channels=FL,fl"), /once/);
    assert.match(note(3, "INFO title=private"), /Unknown/);
    assert.equal(note(3, "Private note"), "");
    review(
        JSON.stringify({
            at_ms: 9000,
            read_ms: 6000,
            zone: { on: true, mode: "Stereo", db: -45 },
            signal: { codec: "PCM" },
        }),
    );
    assert.deepEqual(fields(1), {});
    assert.equal(note(1, "INFO on=on | codec=PCM"), "on unavailable / codec unavailable");
    assert.equal(note(1, "INFO level=35"), "level unavailable");
    assert.equal(rows.children[0].children[1].textContent, "Expired");
    review(JSON.stringify({ at_ms: 9000, read_ms: 6000, unavailable: true }));
    assert.equal(rows.children[0].children[1].textContent, "Offline");
    for (const [db, level] of [
        [-80, 0],
        [0, 80],
        [18, 98],
        [null, 80],
    ]) {
        review(JSON.stringify({ at_ms: 500, read_ms: 40, zone: { on: true, db } }));
        assert.equal(note(1, "INFO level=" + level), db == null ? "level unavailable" : "level matches");
    }
    console.log("Receiver timeline and local INFO notes separated input, processing, expiry and output.");
}

// Even two consecutive ready recordings can belong to the same login.
// No late reply may put the old review back or download a different trace.
{
    const ui = roomElements();
    const actions = {};
    const reads = [];
    const page = runInNewContext(
        read("modules/local_admin/room/recording.js") + "\nsetupRecording(); ({presentRecording})",
        {
            ...ui,
            action(button, _output, _wait, task) {
                actions[button] = task;
            },
            api(path, body) {
                assert.equal(path, "denon-recording");
                const pending = Promise.withResolvers();
                reads.push({ ...pending, ...body });
                return pending.promise;
            },
            saveFile() {
                assert.fail("stale export");
            },
        },
    );
    page.presentRecording({ id: 10, phase: "ready" });
    const review = actions.recordReview();
    const download = actions.recordDownload();
    const discard = actions.recordDiscard();
    assert.deepEqual(
        reads.map((v) => [v.action, v.id]),
        [
            ["download", 10],
            ["download", 10],
            ["discard", 10],
        ],
    );
    page.presentRecording({ id: 11, phase: "ready" });
    for (const read of reads) read.resolve({ id: 10, text: "stale review" });
    await Promise.all([review, download, discard]);
    assert.equal(ui.el("recordReview").hidden, false);
    assert.equal(ui.el("recordingReview").hidden, true);
    const latest = actions.recordDownload();
    assert.equal(reads.at(-1).id, 11);
    reads.at(-1).resolve({ id: 10, text: "another recording" });
    await latest;
    console.log("Delayed review, download and discard could not replace the new recording.");
}

// A poll during confirmation cannot retarget a removal to the new pairing.
{
    const current = {};
    const sent = [];
    let accept = false;
    let message = "";
    const forget = runInNewContext(
        read("modules/local_admin/room/setup.js") + "\ndiscovery = { saved() {} }; forgetConnection",
        {
            current,
            display() {},
            confirm(text) {
                message = text;
                current.guide = { revision: "replacement" };
                return accept;
            },
            api: async (name, form) => sent.push({ name, ...form }),
        },
    );
    await assert.rejects(forget("shield"), /Unlock setup/);
    current.guide = { revision: "first" };
    assert.equal(await forget("tv"), false);
    assert.match(message, /LG TV/);
    assert.deepEqual(sent, []);
    accept = true;
    for (const device of ["denon", "tv", "shield", "home_assistant"]) {
        current.guide = { revision: "reviewed" };
        current.savedAddresses = { [device]: "example.invalid" };
        assert.equal(await forget(device), true);
        assert.match(message, /example.invalid/);
        assert.deepEqual(sent.pop(), { name: "forget", device, revision: "reviewed" });
    }
    console.log("Forget reviewed the saved address and used the original setup revision.");
}

// The Denon can show an absolute level while the puck stores dB.
{
    const input = {
        validity: { valid: true },
        get valueAsNumber() {
            return Number(this.value);
        },
    };
    const labels = {};
    let prompt, submitted;
    let accept = false;
    const limit = runInNewContext(
        read("modules/local_admin/room/setup.js") + "\n({showVolumeLimit, showLimitHelp, saveLimit})",
        {
            el: () => input,
            show() {},
            report() {},
            write: (id, text) => (labels[id] = text),
            confirm: (message) => {
                prompt = message;
                return accept;
            },
            api: async (path, body) => {
                assert.equal(path, "volume-limit");
                submitted = body;
            },
            display() {},
        },
    );
    const settings = {
        connected: { denon: true },
        volumeLimit: { model: "Receiver", host: "example.invalid", db: -42.5, revision: "1-1" },
    };
    limit.showVolumeLimit(settings);
    assert.match(labels.limitHelp, /-42.5 dB \(37.5 on the 0-98 scale\)/);
    input.value = "0";
    limit.showLimitHelp();
    assert.match(labels.limitHelp, /80 on the 0-98 scale/);
    await limit.saveLimit(0);
    assert.match(prompt, /0 dB \(80 on the 0-98 scale\)/);
    assert.equal(submitted, undefined);
    // A regular poll leaves a draft alone, but a restore or a reopened
    // setup window must clear it even if the same ceiling is visible.
    limit.showVolumeLimit(settings);
    assert.equal(input.value, "0");
    const current = { ...settings.volumeLimit, revision: "2-1" };
    limit.showVolumeLimit({ ...settings, volumeLimit: current });
    assert.equal(input.valueAsNumber, -42.5);
    accept = true;
    await limit.saveLimit(-43);
    assert.equal(submitted.previous, current);
    assert.equal(submitted.db, -43);
    input.validity.valid = false;
    limit.showLimitHelp();
    assert.doesNotMatch(labels.limitHelp, /0-98/);
    console.log("Denon volume preview and confirmation used the same display scale.");
}

// Exercise the same mark, refresh and export handlers used by the phone.
{
    const panel = { open: true };
    const controls = {
        routeCheck: panel,
        routePlan: { value: "tv-off" },
        routeShield: {},
        routeNetwork: { value: "unknown" },
        routeMethodLabel: {},
        routeMethod: { value: "unknown" },
        routeButtonsLabel: {},
        routeButtons: { value: "unknown" },
        routeProgress: "",
        routeMarks: {},
        routeDark: {},
        routeStable: {},
        routeVisible: {},
        routeAbsent: {},
        routeMark: {},
        routeSave: {},
        routeReset: {},
        routeRows: {
            replaceChildren() {},
            insertRow: () => ({ append() {}, insertCell: () => ({}) }),
        },
    };
    let report;
    let id = 0;
    let pending = null;
    const operations = [];
    const refresh = runInNewContext(read("modules/local_admin/room/routes.js") + "\nsetupRoutes()", {
        el: (id) => controls[id],
        document: { createElement: () => ({}) },
        show: (id, visible) => (controls[id].hidden = !visible),
        write: (id, value) => (controls[id] = value),
        saveFile: (_name, text) => (report = JSON.parse(text)),
        async api(path, body) {
            assert.equal(path, "route-recording");
            assert.deepEqual(
                Object.keys(body).sort(),
                body.action === "start" ? ["action"] : ["action", "id"],
            );
            operations.push(body.action);
            if (body.action === "start") {
                if (pending) return pending;
                return { id: ++id, recording: true, seconds: 120, changes: 0 };
            }
            if (body.action !== "discard") assert.equal(body.id, id);
            if (body.action === "download") return { id, events: [{ device: "tv", on: true, at_ms: 0 }] };
            return { id: body.id, recording: true, seconds: 100, changes: 1 };
        },
    });
    const sample = (tv, time, active = true, hasLog = active, gap) =>
        refresh({
            connected: { tv: true },
            watch: { active },
            readings: { tv },
            checked: { tv: time },
            routeRecording: hasLog
                ? { id, recording: true, seconds: 119, changes: 0, tv_gap: gap }
                : undefined,
        });
    const lost = { error: "private connection details" };
    sample({ on: true }, 1);
    await controls.routeMark.onclick();
    await controls.routeDark.onclick();
    assert.match(controls.routeProgress, /Dark screen noted/);
    sample({ on: true }, 1, true, false);
    assert.ok(!controls.routeSave.hidden);
    sample({ on: false, model: "private intermediate model" }, 2);
    assert.match(controls.routeProgress, /Recorded 1 event/);
    sample(lost, 3);
    sample(lost, 4);
    sample({ on: true }, 5);
    await controls.routeSave.onclick();
    assert.match(controls.routeHint, /Standby/);
    assert.deepEqual(operations, ["start", "dark", "download"]);
    assert.equal(report.plan, "tv-off");
    assert.equal(report.timeline.events[0].device, "tv");
    assert.deepEqual(report.tvGap, { issue: "Unavailable", previous: { on: false, checked: 2 } });
    assert.equal(report.latest.tv.on, true);
    assert.ok(!JSON.stringify(report).includes("private"));

    controls.routeReset.onclick();
    await controls.routeMark.onclick();
    sample({ stale: true, on: false }, 6);
    await controls.routeSave.onclick();
    assert.deepEqual(report.tvGap, { issue: "Expired", previous: { on: true, checked: 5 } });
    assert.doesNotMatch(controls.routeHint, /Standby/);
    // The phone last saw On, but the faster equipment trace saw Standby.
    const gap = { previous_on: false, issue: "Unavailable", at_ms: 1250 };
    sample({ on: true }, 7, true, true, gap);
    assert.match(controls.routeHint, /puck.*1\.25 s.*Standby/);
    sample({ on: true }, 8);
    assert.match(controls.routeHint, /Standby/);
    controls.routeReset.onclick();
    assert.doesNotMatch(controls.routeHint, /Standby/);
    await controls.routeMark.onclick();
    sample(lost, 9, true, true, { issue: "Expired", at_ms: 500 });
    assert.match(controls.routeHint, /unknown/);
    assert.doesNotMatch(controls.routeHint, /Standby|reported On/);

    panel.open = false;
    panel.ontoggle();
    assert.ok(controls.routeSave.hidden);
    panel.open = true;
    sample({ on: true }, 7);
    await controls.routeMark.onclick();
    sample({ on: false }, 8, false);
    assert.ok(controls.routeSave.hidden);
    assert.match(controls.routeProgress, /Comparison ended/);
    sample({ on: true }, 9);
    await controls.routeMark.onclick();
    sample(lost, 10, true, false);
    sample({ on: true }, 11, true, false);
    assert.ok(controls.routeSave.hidden);
    assert.match(controls.routeProgress, /Comparison ended/);
    assert.ok(!controls.routeMark.disabled);
    sample({ on: true, app_id: "shared", input_unresolved: true }, 10);
    await controls.routeMark.onclick();
    sample({ on: true, app_id: "shared", input_id: "HDMI_1", input_label: "private" }, 11);
    await controls.routeSave.onclick();
    assert.equal(report.before.tv.input_unresolved, true);
    assert.equal(report.before.tv.input_id, undefined);
    assert.equal(report.before.tv.app_id, "shared");
    assert.equal(report.latest.tv.input_unresolved, undefined);
    assert.equal(report.latest.tv.input_id, "HDMI_1");
    assert.ok(!JSON.stringify(report).includes("private"));
    controls.routeReset.onclick();
    const hdmi = (cast, on = false) =>
        refresh({
            connected: { tv: true, shield: true },
            watch: { active: true },
            cast: { active: true },
            readings: { tv: { on: true }, shield: { on, app_id: on ? "test" : "private-app" }, cast },
            checked: { tv: 10, shield: 10 },
            routeRecording: { id, recording: true, seconds: 99, changes: 1 },
        });
    hdmi({ active_input: false, hdmi_standby: false, playback: { title: "private title" } });
    await controls.routeMark.onclick();
    hdmi({ stale: true, active_input: true, hdmi_standby: true });
    await controls.routeStable.onclick();
    await controls.routeSave.onclick();
    assert.equal(report.before.shield.active_input, false);
    assert.equal(report.before.shield.hdmi_standby, false);
    assert.equal(report.latest.shield.active_input, undefined);
    assert.equal(report.latest.shield.hdmi_standby, undefined);
    assert.ok(!JSON.stringify(report).includes("private"));
    controls.routeReset.onclick();
    assert.equal(report.shieldTrial, undefined);
    controls.routePlan.value = "shield-wake";
    controls.routePlan.onchange();
    assert.equal(controls.routeShield.hidden, false);
    controls.routeNetwork.value = "ethernet";
    controls.routeMethod.value = "remote";
    controls.routeButtons.value = "off";
    await controls.routeMark.onclick();
    for (const field of [controls.routeNetwork, controls.routeMethod, controls.routeButtons])
        assert.equal(field.disabled, true);
    hdmi({ active_input: true }, true);
    await controls.routeSave.onclick();
    assert.deepEqual(report.shieldTrial, {
        network: "ethernet",
        method: "remote",
        simplifiedWakeButtons: "off",
    });
    assert.equal(report.before.shield.on, false);
    assert.equal(report.latest.shield.on, true);
    controls.routeReset.onclick();
    controls.routePlan.value = "shield-sleep";
    controls.routePlan.onchange();
    assert.equal(controls.routeMethodLabel.hidden, true);
    assert.equal(controls.routeButtonsLabel.hidden, true);
    await controls.routeMark.onclick();
    await controls.routeSave.onclick();
    assert.deepEqual(report.shieldTrial, { network: "unknown" });
    controls.routeReset.onclick();
    controls.routePlan.value = "captions";
    controls.routePlan.onchange();
    assert.equal(controls.routeShield.hidden, true);
    const captions = (selected) => ({ playback: { captions: { listed: 2, selected, url: "private" } } });
    hdmi(captions(null), true);
    await controls.routeMark.onclick();
    assert.ok(!controls.routeVisible.hidden && !controls.routeAbsent.hidden);
    await controls.routeAbsent.onclick();
    hdmi(captions(0), true);
    await controls.routeSave.onclick();
    assert.equal(report.shieldTrial, undefined);
    assert.equal(report.before.shield.captions_listed, 2);
    assert.equal(report.before.shield.captions_selected, undefined);
    assert.equal(report.latest.shield.captions_selected, 0);
    hdmi(captions(1), true);
    await controls.routeVisible.onclick();
    await controls.routeSave.onclick();
    assert.equal(report.latest.shield.captions_selected, 1);
    assert.ok(!JSON.stringify(report).includes("private"));
    for (const bad of [{ stale: true }, { active_input: false }, { hdmi_standby: true }, { error: "bad" }]) {
        hdmi({ ...captions(1), ...bad }, true);
        await controls.routeSave.onclick();
        assert.equal(report.latest.shield.captions_selected, undefined);
    }
    hdmi(captions(1));
    await controls.routeSave.onclick();
    assert.equal(report.latest.shield.captions_listed, undefined);
    controls.routeReset.onclick();
    let ready;
    pending = new Promise((resolve) => {
        ready = resolve;
    });
    const start = controls.routeMark.onclick();
    panel.open = false;
    panel.ontoggle();
    ready({ id: ++id, recording: true });
    await start;
    assert.equal(operations.at(-1), "discard");
    assert.ok(controls.routeSave.hidden);
    refresh({ connected: { tv: false } });
    assert.equal(panel.open, false);
    console.log("TV comparison preserved observed standby across reconnect without inferring it from loss.");
}

const scenes = JSON.parse(read("src/defaults/scenes.json"));
const room = JSON.parse(read("src/defaults/room.json"));
const fields = new Map();
const grid = { replaceChildren: () => fields.clear(), append() {}, setAttribute() {} };
const document = {
    createElement(tag) {
        if (tag === "div") return grid;
        if (tag === "button") return { setAttribute() {} };
        if (tag === "label") return { append: (name, input) => fields.set(name, input) };
        if (tag === "select")
            return {
                options: [],
                add(option) {
                    this.options.push(option);
                },
            };
        return {
            get valueAsNumber() {
                return Number(this.value);
            },
        };
    },
};
const context = {
    document,
    Option: class {
        constructor(text, value) {
            Object.assign(this, { text, value });
        }
    },
};
const makeForm = runInNewContext(read("modules/local_admin/web/room_editor.js") + "\nroomFields", context);
const form = makeForm({ replaceChildren() {} }, { scenes });
const plan = structuredClone(room);
delete plan.subscenes.audio_on.receiver_on_ms;
plan.subscenes.audio_on.required = false;
form.fill(plan);
const original = structuredClone(plan);
const startup = fields.get("Simulator startup");
assert.deepEqual(
    startup.options.map((option) => option.value),
    ["off", ...scenes.map((s) => s.id)],
);
startup.value = "off";
fields.get("Maximum (dB)").value = "-13.5";
fields.get("Total attempts").value = "4";
fields.get("sub_a").value = "Front sub";
form.write(plan);
original.demo.initial_scene = "off";
original.demo.volume.max_db = -13.5;
original.scene_worker.max_attempts = 4;
original.switches.sub_a.label = "Front sub";
assert.deepEqual(plan, original, "Form changed settings outside the edited fields");

// Switching back from JSON must discard old bindings, including optional groups.
const minimal = { version: 4, demo: structuredClone(room.demo), scene_worker: { ...room.scene_worker } };
form.fill(minimal);
assert.ok(!fields.has("sub_a"));
fields.get("Timeout (ms)").value = "750";
form.write(minimal);
assert.equal(minimal.scene_worker.timeout_ms, 750);
assert.deepEqual(Object.keys(minimal), ["version", "demo", "scene_worker"]);
assert.deepEqual(plan, original);
console.log("Room form preserved optional delays, custom groups and sparse JSON.");

// The same controls should edit a property or the short field without ever
// inserting two goals for the same setting.
const makeScenes = runInNewContext(
    read("modules/local_admin/web/scenes_editor.js") + "\nsceneFields",
    context,
);
const editor = makeScenes(
    { replaceChildren() {} },
    {
        groups: [],
        bindings: { source: "input", "receiver.compression": "compression", "tv.input": "tvInput" },
    },
);
const night = { ...scenes[1], ensure: { source: "MPLAY", "receiver.compression": "high" } };
delete night.input;
delete night.audio;
editor.fill([night]);
const source = fields.get("Receiver input");
const level = fields.get("Compression");
assert.equal(source.value, "MPLAY");
assert.equal(level.value, "high");
source.value = "BD";
level.value = "medium";
editor.write([night]);
assert.deepEqual(night.ensure, { source: "BD", "receiver.compression": "medium" });
assert.equal(night.audio, undefined);
assert.equal(night.input, undefined);
level.value = source.value = "";
editor.write([night]);
assert.equal(night.ensure, undefined);
level.value = "low";
editor.write([night]);
assert.equal(night.ensure["receiver.compression"], "low");
editor.fill([scenes[1]]);
fields.get("Compression").value = "high";
editor.write([scenes[1]]);
assert.equal(scenes[1].audio.compression, "high");
assert.equal(scenes[1].ensure, undefined);
fields.get("Check LG input ID").value = "HDMI_2";
editor.write([scenes[1]]);
assert.equal(scenes[1].ensure["tv.input"], "HDMI_2");
editor.fill([scenes[1]]);
assert.equal(fields.get("Check LG input ID").value, "HDMI_2");
fields.get("Check LG input ID").value = "";
editor.write([scenes[1]]);
assert.equal(scenes[1].ensure, undefined);
assert.equal(scenes[1].audio.compression, "high");
console.log("Scene controls preserved, cleared and restored named targets.");

const conditional = {
    ...night,
    rules: [
        {
            when: "after_route",
            if: { device: "denon", field: "signal.codec", equals: "DTS-HD MA" },
            then: [{ ensure: "receiver.compression", value: "high" }],
            else: [],
            unknown: "skip",
        },
    ],
};
delete conditional.ensure;
const expected = structuredClone(conditional.rules);
editor.fill([conditional]);
assert.equal(fields.get("Compression").disabled, true);
fields.get("Tile name").value = "Movies";
editor.write([conditional]);
assert.equal(conditional.label, "Movies");
assert.deepEqual(conditional.rules, expected);
assert.equal(conditional.audio, undefined);
console.log("The scene form kept conditional compression separate from fixed settings.");

// The same plug appears in both role pickers, once for each possible assignment.
{
    const rows = [];
    const controls = {
        switches: {
            children: rows,
            replaceChildren: () => (rows.length = 0),
            append: (row) => rows.push(row),
        },
        assign: { scrollIntoView() {} },
        token: {},
        origin: { value: "https://example.invalid" },
        allowHttp: {},
        securityLink: { removeAttribute() {} },
        linkFields: {},
    };
    const actions = {};
    const scripts = ["home_assistant", "setup"].map((name) =>
        read("modules/local_admin/room/" + name + ".js"),
    );
    const el = (id) => (controls[id] ??= {});
    const setup = runInNewContext(scripts.join("\n;\n") + "\nsetupEnrollment", {
        current: {
            roles: { a: "First", b: "Second" },
            connected: {},
            pairingSeconds: { home_assistant: 90 },
        },
        AbortController,
        crypto,
        URL,
        api,
        devicePicker() {},
        setInterval() {},
        clearInterval() {},
        el,
        value: (id) => el(id).value,
        action: (id, _output, _wait, task) => (actions[id] = task),
        show: (id, visible) => (el(id).hidden = !visible),
        write() {},
        report() {},
        Option: context.Option,
        document: {
            createElement: (tag) => ({
                dataset: {},
                classList: { toggle() {} },
                add() {},
                append(title, picker, code) {
                    if (tag === "span") this.badge = title;
                    else this.parts = { select: picker, code, ".link-state": title.badge };
                },
                querySelector(name) {
                    return this.parts[name];
                },
            }),
        },
        FormData: class {
            constructor() {
                return rows.map(({ parts }) => [parts.select.name, parts.select.value]);
            }
        },
    });
    const x = "switch.plug_1";
    const y = "switch.plug_2";
    let offline = false;
    const calls = [];
    let held;
    function hold(route) {
        held = {
            route,
            started: Promise.withResolvers(),
            reply: Promise.withResolvers(),
            cancel: Promise.withResolvers(),
        };
    }
    async function api(route, form, signal) {
        calls.push({ route, attempt: form.attempt, signal });
        if (route === "cancel-pairing") return held.cancel.promise;
        if (held?.route === route) {
            held.started.resolve();
            await held.reply.promise; // Even a transport ignoring abort must be harmless.
        }
        if (route === "tv" || route === "shield-start") return {};
        if (route === "switches")
            return {
                choices: { [x]: { label: "Plug", state: "on" }, [y]: { label: "Plug", state: "off" } },
                assigned: { a: x, b: y },
                accessories: [],
            };
        assert.equal(route, "check-links");
        if (offline) throw Error("Offline");
        return {
            states: { a: form.switches.a === x ? "off" : "on", b: form.switches.b === y ? "on" : "off" },
        };
    }
    setup();
    const badges = () => rows.map((row) => row.querySelector(".link-state").textContent);
    await actions.ha();
    assert.deepEqual(badges(), ["on", "off"]);
    await actions.checkLinks();
    assert.deepEqual(badges(), ["off", "on"]);
    rows[0].parts.select.value = y;
    rows[1].parts.select.value = x;
    controls.switches.onchange();
    assert.deepEqual(badges(), ["on", "off"]);
    offline = true;
    await assert.rejects(actions.checkLinks(), /Offline/);
    assert.deepEqual(badges(), ["Unchecked", "Unchecked"]);
    offline = false;
    await actions.checkLinks();
    assert.deepEqual(badges(), ["on", "off"]);
    console.log("Outlet readings followed channel IDs through reassignment, outage and retry.");

    // Let a stale response beat cancellation when the connection is edited.
    for (const [route, field, value] of [
        ["switches", "origin", "https://other.invalid"],
        ["check-links", "token", "replacement"],
        ["switches", "allowHttp", true],
    ]) {
        hold(route);
        const pending = route === "switches" ? actions.ha() : actions.checkLinks();
        await held.started.promise;
        const original = calls.at(-1);
        if (field === "allowHttp") {
            controls.allowHttp.checked = value;
            controls.allowHttp.onchange();
        } else {
            controls[field].value = value;
            controls[field].oninput();
        }
        const cancel = calls.at(-1);
        assert.equal(cancel.route, "cancel-pairing");
        assert.equal(cancel.attempt, original.attempt);
        assert.equal(rows.length, 0);
        held.reply.resolve();
        assert.equal(await pending, undefined, "Late reply repopulated an edited connection");
        assert.ok(original.signal.aborted);
        assert.ok(controls.assign.hidden);
        assert.equal(rows.length, 0);
        assert.equal(controls.linkFields.disabled, false);
        const old = held;
        held = undefined;
        await actions.ha();
        assert.notEqual(calls.at(-1).attempt, original.attempt);
        if (field === "token") old.cancel.reject(Error("Offline"));
        else old.cancel.resolve();
        await actions.checkLinks();
        assert.deepEqual(badges(), ["off", "on"]);
    }
    assert.ok(calls.every(({ route }) => ["switches", "check-links", "cancel-pairing"].includes(route)));
    console.log("Changing HA address, token or HTTP consent retired the old channel review.");

    // The same edited-target rule applies to TV approvals and Shield codes.
    for (const [route, action, field] of [
        ["tv", "tv", "tvHost"],
        ["shield-start", "shieldStart", "shieldHost"],
    ]) {
        hold(route);
        controls[field].value = "192.0.2.10";
        const pending = actions[action]();
        await held.started.promise;
        const original = calls.at(-1);
        controls[field].value = "192.0.2.11";
        controls[field].oninput();
        assert.ok(original.signal.aborted);
        assert.equal(calls.at(-1).attempt, original.attempt);
        held.reply.resolve();
        assert.equal(await pending, undefined);
        held.cancel.resolve();
    }
}

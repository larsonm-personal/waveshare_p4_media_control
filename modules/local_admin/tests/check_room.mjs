// Exercise form writes on the same object handed back by the JSON editor.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const read = (path) => readFileSync(new URL("../../../" + path, import.meta.url), "utf8");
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

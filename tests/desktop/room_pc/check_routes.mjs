// The browser comparison must never revive old inputs or copy private room data.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const source = new URL("../../../desktop/room_pc/web/routes.js", import.meta.url);
const snapshot = runInNewContext(readFileSync(source, "ascii") + "\nrouteSnapshot");
const room = {
    watch: { active: true },
    profile: { host: "private" },
    connected: { tv: true, denon: true, shield: true, home_assistant: true },
    checked: { tv: 80, denon: 79, shield: 78 },
    readings: {
        tv: { on: true, model: "LG", input_id: "HDMI2", input_label: "private", sound_output: "arc" },
        denon: { on: true, input: "MPLAY" },
        shield: { on: true, app_id: "example.player", revision: "private" },
        home_assistant: { switch: "private" },
    },
};
const before = snapshot(room);
room.readings.tv = { on: true, app_id: "example.tv", app_title: "private" };
room.readings.denon.input = "BD";
const latest = snapshot(room);
assert.equal(before.tv.input_id, "HDMI2");
assert.equal(before.denon.input, "MPLAY");
assert.equal(latest.tv.app_id, "example.tv");
assert.equal(latest.tv.input_id, undefined);
assert.equal(latest.denon.input, "BD");
assert.equal(latest.shield.app_id, "example.player");
assert.equal(latest.denon.checked, 79);
assert.doesNotMatch(JSON.stringify({ before, latest }), /private/);

room.readings.expired_inputs = { tv: true };
room.readings.denon.stale = true;
room.readings.shield.error = "private";
const lost = snapshot(room);
assert.equal(lost.tv.issue, "Expired");
assert.equal(lost.tv.app_id, undefined);
assert.equal(lost.denon.input, undefined);
assert.equal(lost.shield.issue, "Unavailable");
assert.doesNotMatch(JSON.stringify(lost), /private|example/);

room.readings = { tv: { on: false, input_id: "HDMI2" } };
room.connected.shield = false;
const standby = snapshot(room);
assert.equal(standby.tv.on, false);
assert.equal(standby.tv.input_id, undefined);
assert.equal(standby.denon.issue, "Waiting");
assert.equal(standby.shield, undefined);
room.watch.active = false;
assert.equal(snapshot(room).tv.issue, "Paused");

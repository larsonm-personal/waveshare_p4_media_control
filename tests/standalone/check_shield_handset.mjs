// Exercise the installed 2019 map across sleep and wake. Assignments
// here use spare regions and do not describe factory button behavior.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { inspect } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { shield } from "./shield.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const host = "192.0.2.15";
const commands = [];
const edits = [];
const peer = await shield(
    { cert: readFileSync(cert), key: readFileSync(key) },
    { onKey: (frame) => commands.push(frame.toString("hex")), onEdit: (frame) => edits.push(frame) },
);
const denon = await receiver();
denon.state.input = "MPLAY";
const wheel = JSON.parse(readFileSync(new URL("../../src/defaults/room.json", import.meta.url)));
const layout = wheel.remotes.shield;
layout.hide_tags = [];
layout.overrides = {};
for (const [id, command] of Object.entries({
    menu: "app_menu",
    voice: "captions_toggle",
    netflix: "settings",
    forward: "next",
    rewind: "previous",
    volume_up: "play",
    volume_down: "pause",
})) {
    layout.overrides[id] = { action: { action: "remote.key", key: command } };
}
const room = await openRoom(folder, image, {
    drive: new Map([["room.jsonc", Buffer.from(JSON.stringify(wheel))]]),
    route(ip, port) {
        if (ip === "192.0.2.10" && port === 8080) return denon.target;
        if (ip === host) return { 6466: peer.remote.target, 6467: peer.pairing.target }[port];
        return undefined;
    },
});
const { board, api, advance, until } = room;
try {
    await until(() => board.ready && board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const menu = await api("remote-settings", {});
    const map = menu.profiles.find((p) => p.id === "shield-2019");
    assert.equal(map.buttons.length, 16);
    assert.deepEqual(menu.selected.remotes.shield.overrides, layout.overrides);
    const form = { host, attempt: "handset" };
    await room.operation("shield-start", form);
    await room.operation("shield", { ...form, code: peer.code });
    await inspect(room, "original app", (v) => v.readings.shield?.app_id === "org.app");

    async function tap(id) {
        const { polygon } = map.buttons.find((item) => item.id === id);
        const center = (axis) => Math.round(polygon.reduce((sum, p) => sum + p[axis], 0) / polygon.length);
        const { dial } = await api("state");
        return api("input", {
            version: dial.version,
            revision: dial.handsets.revision,
            handset: "shield",
            x: center(0),
            y: center(1),
        });
    }
    async function expectKey(id, packet) {
        const before = commands.length;
        await tap(id);
        await until(() => commands.length > before, id, 2400);
        await advance(160);
        assert.deepEqual(commands.slice(before), [packet], id);
    }

    await room.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const ready = await inspect(room, "Shield selected", (v) => v.dial.castReady);
    await api("input", { version: ready.dial.version, page: "home" });
    peer.focus(36);
    const { textTarget: old } = await inspect(room, "original field", (v) => v.textTarget?.app === "org.app");
    peer.reportPower(false);
    await inspect(room, "sleep", (v) => v.readings.shield?.on === false);
    peer.focus(37);
    await advance(450);
    peer.reportPower(true);
    const awake = await inspect(room, "wake", (v) => v.readings.shield?.on === true);
    assert.ok(!awake.readings.shield.app_id);
    assert.equal(awake.textTarget, undefined);
    for (const id of ["menu", "toggle", "forward", "voice"]) {
        const { dial } = await tap(id);
        assert.equal(dial.feedback.state, "blocked", id);
        assert.equal(dial.feedback.text, "No app reported", id);
    }
    await advance(300);
    assert.deepEqual(commands, []);
    await expectKey("up", "520408131003");
    await expectKey("select", "520408171003");
    await expectKey("netflix", "520508b0011003");
    console.log("Wake ignored sleeping focus. Navigation and Settings were available without an app.");

    const { dial } = await api("state");
    await api("input", { version: dial.version, page: "home" });
    peer.focus(38);
    const { textTarget: fresh } = await inspect(room, "fresh field", (v) => v.textTarget?.app === "org.app");
    assert.notEqual(fresh.revision, old.revision);
    await api("shield-text", { version: fresh.version, revision: old.revision, text: "old" }, 409);
    await expectKey("menu", "520408521003");
    await expectKey("voice", "520508af011003");
    await expectKey("toggle", "520408551003");
    await expectKey("forward", "520408571003");
    await expectKey("rewind", "520408581003");
    await expectKey("volume_up", "5204087e1003");
    await expectKey("volume_down", "5204087f1003");
    assert.deepEqual(edits, []);
    console.log("A new field restored typing and each app key sent one short press.");
    process.exit(0);
} catch (error) {
    console.error(error, commands, board.serial.slice(-450));
    process.exit(1);
}

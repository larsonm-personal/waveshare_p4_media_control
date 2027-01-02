// Exercise the installed MR26GA map against the webOS input socket.
// App shortcuts are spare test buttons, not claims about their factory actions.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { inspect } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const host = "192.0.2.20";
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const wheel = JSON.parse(readFileSync(new URL("../../src/defaults/room.json", import.meta.url)));
const layout = wheel.remotes.tv;
layout.hide_tags = [];
layout.overrides = { guide: { action: { action: "tv.input", value: "HDMI_2" } } };
for (const [id, command] of Object.entries({
    channel_up: "wheel_up",
    channel_down: "wheel_down",
    heart: "tv_cc",
    more: "info",
    netflix: "play",
    prime: "pause",
    disney: "stop",
    lg_channels: "rewind",
    news: "forward",
    youtube: "exit",
})) {
    layout.overrides[id] = { action: { action: "remote.key", key: command } };
}
const room = await openRoom(folder, image, {
    drive: new Map([["room.jsonc", Buffer.from(JSON.stringify(wheel))]]),
    route(address, port) {
        if (address === host && port === 3001) return tv.target;
        if (address === "192.0.2.10" && port === 8080) return denon.target;
        return undefined;
    },
});
const { board, api, advance, until } = room;
const button = (name) => `type:button\nname:${name}\n\n`;
const scroll = (dy) => `type:scroll\ndx:0\ndy:${dy}\n\n`;

try {
    await until(() => board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const menu = await api("remote-settings", {});
    const map = menu.profiles.find((p) => p.id === "lg-ai-mr26ga-us");
    assert.equal(map.buttons.length, 24);
    assert.deepEqual(menu.selected.remotes.tv.overrides, layout.overrides);
    await room.operation("tv", { host, attempt: "lg-handset" });
    await until(() => tv.log.inputs === 1, "LG input connection");
    tv.reportApp("fixture.video");
    await advance(650);

    function centerOf(id) {
        const { polygon } = map.buttons.find((item) => item.id === id);
        const center = (axis) => Math.round(polygon.reduce((sum, p) => sum + p[axis], 0) / polygon.length);
        return { x: center(0), y: center(1) };
    }
    async function tap(id) {
        const { dial } = await api("state");
        return api("input", {
            version: dial.version,
            revision: dial.handsets.revision,
            handset: "tv",
            ...centerOf(id),
        });
    }
    async function expectKey(id, packet) {
        const before = tv.log.keys.length;
        await tap(id);
        await until(() => tv.log.keys.length > before, id, 2200);
        await advance(160);
        assert.deepEqual(tv.log.keys.slice(before), [packet], id);
    }
    for (const [id, name] of [
        ["home_hub", "INPUT_HUB"],
        ["up", "UP"],
        ["right", "RIGHT"],
        ["down", "DOWN"],
        ["left", "LEFT"],
        ["select", "ENTER"],
        ["back", "BACK"],
        ["heart", "CC"],
        ["more", "INFO"],
        ["netflix", "PLAY"],
        ["prime", "PAUSE"],
        ["disney", "STOP"],
        ["lg_channels", "REWIND"],
        ["news", "FASTFORWARD"],
        ["youtube", "EXIT"],
    ])
        await expectKey(id, button(name));
    await expectKey("channel_up", scroll(-1));
    await expectKey("channel_down", scroll(1));
    assert.equal(tv.log.inputs, 1);
    console.log("MR26GA cursor, OK, Back, Home Hub, CC, playback and both wheel directions sent once.");

    const before = tv.log.keys.length;
    for (const [id, reason] of [
        ["ai", "Key disabled"],
        ["volume_up", "TV volume unavailable"],
        ["volume_down", "TV volume unavailable"],
    ]) {
        const { dial } = await tap(id);
        assert.equal(dial.feedback.state, "blocked", id);
        assert.equal(dial.feedback.text, reason, id);
    }
    await advance(350);
    assert.equal(tv.log.keys.length, before);
    tv.dropInput();
    await until(() => tv.log.inputs > 1, "replacement LG input socket", 8000);
    await advance(400);
    assert.equal(tv.log.keys.length, before);
    await expectKey("channel_up", scroll(-1));
    assert.equal(tv.state.appId, "fixture.video");
    assert.ok(!tv.log.requests.some((uri) => uri.endsWith("switchInput") || uri.endsWith("turnOff")));
    console.log("Blocked buttons stayed local. Only a fresh wheel tap reached the replacement socket.");
    // Exercise the touch controller and encoder against the same paired TV.
    const frame = async () => (await api("state")).dial;
    const art = async () => (await frame()).commands.find((c) => c[0] === "handset");
    async function touch(x, y) {
        board.pointer({ x, y });
        board.pointer(null);
        await advance(450);
    }
    await api("input", { version: (await frame()).version, page: "home" });
    await advance(300);
    await touch(307, 75);
    await touch(340, 133);
    const panel = await frame();
    assert.equal(panel.panel_role, "tv");
    const start = tv.log.keys.length;
    for (const id of ["home_hub", "volume_down"]) {
        const { x, y } = centerOf(id);
        await api("remote-position", {
            role: "tv",
            revision: panel.handsets.revision,
            view: { x: x / map.image.width, y: y / map.image.height, scale: 1 },
        });
        const [, left, top, width] = await art();
        const scale = width / map.image.width;
        board.pointer({ x: left + Math.round(x * scale), y: top + Math.round(y * scale) });
        const held = tv.log.keys.length;
        await advance(1200);
        assert.equal(tv.log.keys.length, held, id);
        board.pointer(null);
        await advance(600);
        assert.deepEqual(tv.log.keys.slice(start), [button("INPUT_HUB")], id);
        if (id === "volume_down") assert.equal((await frame()).feedback.text, "TV volume unavailable");
    }
    const top = (await art())[2];
    board.turn(2);
    await advance(400);
    assert.notEqual((await art())[2], top);
    await touch(137, 77);
    assert.equal((await frame()).page, "home");
    assert.deepEqual(tv.log.keys.slice(start), [button("INPUT_HUB")]);
    assert.equal(tv.state.appId, "fixture.video");
    console.log("Held touches produced no repeat, Input or mute. The dial and Close stayed local.");
    const switches = () => tv.log.requests.filter((uri) => uri.endsWith("switchInput")).length;
    assert.equal(switches(), 0);
    const first = await tap("guide");
    await until(() => tv.state.appId === "com.webos.app.hdmi2", "select HDMI 2", 2500);
    await advance(400);
    const selected = await api("state");
    assert.equal(selected.readings.tv.input_id, "HDMI_2");
    assert.equal(selected.dial.feedback.id, first.receipt);
    assert.equal(selected.dial.feedback.state, "confirmed");
    const repeat = await tap("guide");
    await advance(400);
    const feedback = (await frame()).feedback;
    assert.equal(feedback.id, repeat.receipt);
    assert.equal(feedback.text, "Already set");
    assert.equal(switches(), 1);
    assert.deepEqual(tv.log.keys.slice(start), [button("INPUT_HUB")]);
    console.log("Only the assigned port key switched to HDMI 2. The second tap skipped the write.");
    // Keep the TV online but never confirm the next port change. A local
    // volume turn must finish while the TV worker is still waiting.
    await room.operation("denon", { host: "192.0.2.10", model: denon.state.model });
    tv.reportApp("com.webos.app.hdmi1");
    const ready = await inspect(
        room,
        "both devices",
        (s) => s.readings.tv?.input_id === "HDMI_1" && s.readings.denon?.db === -45,
    );
    await api("volume-limit", { previous: ready.volumeLimit, db: -40 });
    let sent;
    let previous;
    tv.log.switchInput = (input, send, id) => {
        assert.equal(input, "HDMI_2");
        previous = id;
        sent = room.chip.emulated_us();
        send("response", { returnValue: true });
        tv.reportApp("com.webos.app.hdmi1");
    };
    const waiting = await tap("guide");
    await until(() => sent !== undefined, "LG request", 1800);
    await advance(250);
    const pending = (await frame()).feedback;
    assert.equal(pending.id, waiting.receipt);
    assert.equal(pending.state, "pending");
    board.turn(-1);
    await until(() => board.serial.includes("Denon confirmed -45.5"), "Denon readback", 2500);
    assert.ok(room.chip.emulated_us() - sent < 3_000_000);
    const uncertain = "tv / guide -> LG / HDMI_2 - API uncertain";
    assert.ok(!board.serial.includes(uncertain));
    await until(() => board.serial.includes(uncertain), "LG timeout", 3500);
    assert.equal((await api("state")).readings.tv.input_id, "HDMI_1");
    assert.equal(switches(), 2);
    console.log("Denon confirmed a local volume turn during the LG wait. No automatic TV retry.");

    tv.log.switchInput = (_, send) => send("response", { returnValue: false });
    const refused = await tap("guide");
    const result = await inspect(
        room,
        "LG refusal",
        (s) => s.dial.feedback?.id === refused.receipt && s.dial.feedback.state !== "pending",
        1500,
    );
    assert.equal(result.dial.feedback.state, "blocked");
    assert.equal(result.dial.feedback.text, "Request refused");
    assert.equal(result.readings.tv.input_id, "HDMI_1");
    assert.equal(switches(), 3);

    tv.log.switchInput = (_, send) => {
        send("error", undefined, previous);
        send("response", { returnValue: true });
        tv.reportApp("com.webos.app.hdmi2");
    };
    const fresh = await tap("guide");
    await inspect(
        room,
        "fresh LG confirmation",
        (s) =>
            s.dial.feedback?.id === fresh.receipt &&
            s.dial.feedback.state === "confirmed" &&
            s.readings.tv?.input_id === "HDMI_2",
        2000,
    );
    assert.equal(switches(), 4);
    assert.deepEqual(denon.state.writes, ["/goform/formiPhoneAppVolume.xml?1+-45.5"]);
    console.log("LG refusal ended the wait. A late error could not stop a fresh confirmed switch.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-520), tv.log.keys.slice(-2));
    process.exit(1);
}

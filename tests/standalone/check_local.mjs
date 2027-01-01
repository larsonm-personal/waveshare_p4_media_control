// Live access recovery is a top-layer LVGL flow, never an input gesture.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
let room;
const drive = new Map();
const boot = async (saved) => {
    room = await openRoom(folder, image, { saved, drive });
    await ready();
    await room.api("ready");
};
async function ready(count = 1) {
    await room.until(
        () => room.board.ready && room.board.serial.split("Webmin ready").length > count,
        "new listener",
        19000,
    );
}
async function touch(x, y, ms = 310) {
    room.board.pointer({ x, y });
    room.board.pointer(null);
    await room.advance(ms);
}
const menu = async () => {
    await touch(233, 289);
    await touch(233, 359);
};
const assertPrivate = (data) => {
    for (const text of [
        password,
        "ABCDE-FGHJK-LMNPQ-RSTUV",
        "PRIVATE KEY",
        room.fingerprint.replaceAll(":", ""),
    ]) {
        assert.ok(!data.includes(text), "A local detail was exported");
    }
};
try {
    await boot();
    const identity = room.fingerprint;
    await room.api("login", { password });
    const { revision, pages } = await room.api("buttons");
    pages.shortcuts = [{ key: "h", mods: ["ctrl"], bind: "mute" }];
    await room.api("buttons", { action: "apply", revision, draft: JSON.stringify(pages) });
    const current = await room.api("dial");
    await room.api("input", { page: "network", version: current.dial.version });
    await room.advance(460);
    const publicDial = (await room.api("dial")).dial;
    const original = Buffer.from(room.board.pixels);
    const shortcut = drive.get("pages/shortcuts.jsonc");
    assert.match(shortcut.toString(), /mute/);
    await menu();
    const options = Buffer.from(room.board.pixels);
    assert.ok(!options.equals(original));
    await touch(233, 151);
    const certificate = Buffer.from(room.board.pixels);
    assert.ok(!options.equals(certificate));
    const state = await room.api("state");
    assert.deepEqual(state.dial.commands, publicDial.commands);
    assertPrivate(JSON.stringify(state));
    await room.api("input", { version: state.dial.version, gesture: "touch 233 358 233 358" }, 409);
    assert.ok(certificate.equals(room.board.pixels));
    await touch(233, 358);
    assert.ok(options.equals(room.board.pixels));
    await touch(233, 219);
    await touch(150, 350);
    assert.ok(original.equals(room.board.pixels));
    await room.api("state");

    await menu();
    await touch(233, 287);
    await touch(316, 350);
    await touch(316, 350);
    assert.deepEqual(drive.get("pages/shortcuts.jsonc"), shortcut, "second tap erased settings");
    await room.api("state");

    await menu();
    await touch(233, 219);
    await touch(316, 350);
    await ready(2);
    await touch(233, 345);
    await room.api("state", undefined, 401);
    await room.api("login", { password }, 401);
    assert.deepEqual(drive.get("pages/shortcuts.jsonc"), shortcut);
    const saved = room.flash;
    await room.stop();
    await boot(saved);
    assert.equal(identity, room.fingerprint, "Changing login changed certificate");
    await room.api("login", { password }, 401);
    console.log(
        "Passed local access, private certificate, password rotation, session withdrawal and restart.",
    );
} finally {
    await room?.stop();
}

try {
    await boot();
    await room.api("login", { password });
    const identity = room.fingerprint;
    const { dial } = await room.api("dial");
    if (dial.page !== "network") await room.api("input", { version: dial.version, page: "network" });
    await room.advance(350);
    assert.match(drive.get("pages/shortcuts.jsonc").toString(), /mute/);
    await menu();
    await touch(233, 287);
    await touch(316, 350);
    await touch(151, 350);
    await ready(2);
    await room.api("state", undefined, 401);
    await room.api("login", { password }, 401);
    assert.doesNotMatch(drive.get("pages/shortcuts.jsonc").toString(), /mute/);
    assert.equal(JSON.parse(drive.get("wifi_password_entry.json")).wifi.password, "");
    for (const data of drive.values()) assertPrivate(data.toString());
    assertPrivate(room.board.serial);
    const saved = room.flash;
    await room.stop();
    await boot(saved);
    assert.notEqual(room.fingerprint, identity, "Factory reset kept the TLS identity");
    await room.api("login", { password }, 401);
    assert.doesNotMatch(drive.get("pages/shortcuts.jsonc").toString(), /mute/);
    console.log("Passed local reset, stock USB, new identity and old password refusal after reboot.");
} finally {
    await room?.stop();
}
process.exit(0);

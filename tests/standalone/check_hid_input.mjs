// Opt-in live emulator image only. Send raw HID reports, then inspect
// the real controller's published page through an authenticated session.
import { inputPanel } from "./hid_panel.mjs";
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
async function boot(saved) {
    const room = await openRoom(folder, image, { drive, saved });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    return room;
}

let room = await boot();
const page = async () => (await room.api("state")).dial.page;
const callback = (op, token, expected, ...bytes) =>
    inputPanel(room).callback(op, token, expected, ...(op === 2 ? [85, 1] : bytes));
const neutral = [0, 0, 0, 0, 0, 0, 0, 0];
const ctrlH = [1, 0, 11, 0, 0, 0, 0, 0];
const escape = [0, 0, 41, 0, 0, 0, 0, 0];
const report = (token, bytes, expected = "idle") => callback(3, token, expected, 85, 2, 0, 0, ...bytes);

try {
    const { revision, pages } = await room.api("buttons");
    pages.shortcuts = [{ key: "h", mods: ["ctrl"], bind: { action: "page.open", page: "favorites" } }];
    await room.api("buttons", { action: "apply", revision, draft: JSON.stringify(pages) });
    await room.advance(300);
    const view = await room.api("state");
    await room.api("input", { version: view.dial.version, hid: ctrlH }, 400);
    await callback(2, 1, "rejected");
    await inputPanel(room).save(1, 1);
    await callback(2, 1, "attached");
    await report(1, ctrlH);
    assert.equal(await page(), "home");
    await report(1, neutral);
    await report(1, ctrlH, "edge");
    assert.equal(await page(), "favorites");
    await report(1, ctrlH);
    await callback(4, 1, "disconnected");
    await callback(2, 2, "attached");
    await report(2, escape);
    await callback(4, 1, "disconnected");
    assert.equal(await page(), "favorites");
    await report(2, neutral);
    await report(2, escape, "edge");
    assert.equal(await page(), "home");
    console.log("One installed shortcut and one Escape. No held key crossed attachments.");

    await report(2, neutral, "release");
    room.board.pointer({ x: 233, y: 70 });
    await room.advance(150);
    await report(2, ctrlH);
    room.board.pointer(null);
    await room.advance(250);
    await report(2, ctrlH);
    assert.equal(await page(), "home");
    console.log("Local touch took priority. Holding the key past lift did not replay it.");

    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    await report(2, neutral);
    await report(2, ctrlH);
    await room.api("allow-pairing", { allow: false });
    await report(2, ctrlH);
    assert.equal(await page(), "home");

    const flash = room.flash;
    await room.stop();
    room = await boot(flash);
    await callback(2, 3, "attached");
    await report(3, neutral);
    await report(3, ctrlH, "edge");
    assert.equal(await page(), "favorites");
    await inputPanel(room).forget();
    await inputPanel(room).done();
    await inputPanel(room).page("favorites");
    await callback(2, 4, "rejected");
    await report(3, neutral);
    await report(3, escape);
    assert.equal(await page(), "favorites");
    const cleared = room.flash;
    await room.stop();
    room = await boot(cleared);
    await callback(2, 5, "rejected");
    console.log("Setup suppressed keys. Selection and Forget each survived a reboot.");
    process.exit(0);
} catch (error) {
    console.error(error);
    process.exit(1);
}

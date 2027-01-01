// Real room UI and saved profiles. Only the radio callbacks are synthetic.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { inputPanel } from "./hid_panel.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
let room, panel;
const phone = 93;
const shield = 94;
const code = 472189;
async function boot() {
    const saved = room?.flash;
    if (room) await room.stop();
    room = await openRoom(folder, image, { saved, drive });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    panel = inputPanel(room);
}
async function openPlayer() {
    await panel.page("network");
    await panel.tap(233, 289);
    await panel.tap(233, 359);
    await panel.tap(139, 287);
    await panel.tap(233, 261);
}
async function privateEvent(...bytes) {
    room.trial([0, 80, ...bytes]);
    await room.advance(230);
}
const offer = (epoch, token, id) =>
    privateEvent(1, token, id, epoch, 0, 0, 0, 2, code & 255, (code >> 8) & 255, code >> 16);
async function pair(epoch, token, id) {
    await panel.tap(233, id === phone ? 227 : 297);
    const discoverable = panel.title();
    await offer(epoch - 1, token, id);
    assert.ok(discoverable.equals(panel.title()), "Retired invitation accepted");
    await offer(epoch, token, id);
    const prompt = panel.title();
    assert.ok(!discoverable.equals(prompt), "No player prompt");
    const view = await room.api("state");
    for (const publicData of [view, await room.api("dial")]) {
        assert.ok(!JSON.stringify(publicData).includes(String(code)), "Private code escaped");
    }
    await room.api("input", { version: view.dial.version, gesture: "touch 316 350 316 350" }, 409);
    await privateEvent(2, token, id, 7);
    assert.ok(prompt.equals(panel.title()), "Saved without local confirmation");
    await panel.confirm();
    const waiting = panel.title();
    await privateEvent(2, token, id, 7);
    assert.ok(!waiting.equals(panel.title()), "No local save review");
    await panel.confirm();
    assert.ok(!room.board.serial.includes(String(code)), "Private code on serial");
    for (const bytes of drive.values()) assert.ok(!bytes.includes(String(code)), "Private code on USB");
}

// Inspect the actual notification destination and payload separately from
// the descriptor write result. Every report in this test must be neutral.
async function callback(bytes, expected, reports = []) {
    const start = room.board.serial.length;
    room.trial([0, 80, ...bytes]);
    const trace = () => room.board.serial.slice(start);
    const result = () => trace().match(/Player trial (\w+ \w+ \d+)\s/);
    await room.until(result, "player callback " + bytes[0], 3000);
    assert.equal(result()[1], expected, "callback " + bytes[0]);
    const sent = [...trace().matchAll(/Player report (\d+ \d+ \w+)/g)].map((m) => m[1]);
    assert.deepEqual(sent, reports);
}
const write = (token, handle, enabled = 1) => [5, token, 0, handle, 0, enabled, 0];
async function forget() {
    await panel.tap(233, 300);
    await panel.confirm();
}

try {
    await boot();
    await panel.save(1, 1);
    await openPlayer();
    const choose = panel.title();
    await panel.tap(233, 227);
    await offer(1, 1, phone);
    await panel.tap(150, 350);
    await privateEvent(2, 1, phone, 7);
    await openPlayer();
    assert.ok(choose.equals(panel.title()), "Cancel kept an invitation");
    await pair(2, 2, phone);
    const blocked = panel.title();
    assert.ok(!room.board.serial.includes("Player report"));
    await callback(write(2, 24), "false blocked 0");
    await callback(write(2, 21), "false blocked 0");
    await callback(write(2, 22, 2), "false blocked 0");
    await callback([8, 2, 0], "true blocked 0");
    await callback(write(2, 22), "true blocked 0", ["21 0 false"]);
    await callback(write(2, 22), "true ready 1", ["21 0 true"]);
    await room.advance(200);
    const ready = panel.title();
    assert.ok(!blocked.equals(ready));
    await callback([6, 2, 0, 1], "true blocked 0");
    await callback([6, 2, 0, 0], "true ready 1", ["21 0 true"]);
    await callback([7, 2, 0], "true disconnected 0");
    await room.advance(200);
    const offline = panel.title();
    assert.ok(!offline.equals(ready) && !offline.equals(blocked));
    console.log("Phone remained media-only. Congestion and a failed neutral blocked readiness.");

    await boot();
    await openPlayer();
    const selected = panel.title();
    assert.ok(![choose, offline, ready, blocked].some((title) => title.equals(selected)));
    await callback([3, 3, shield, 1], "false selected 0");
    await callback([3, 4, phone, 0], "false selected 0");
    await callback([3, 5, phone, 1], "true blocked 0");
    await callback(write(2, 22), "false blocked 0");
    await callback(write(5, 22), "true blocked 0");
    await callback([4, 5, phone, 5], "true blocked 0");
    await callback([4, 5, phone, 7], "true ready 1", ["21 0 true"]);
    await callback([4, 5, phone, 6], "true blocked 0");
    await callback([4, 5, phone, 7], "true ready 1", ["21 0 true"]);
    await callback([7, 2, 0], "false ready 1");
    await room.advance(220);
    await forget();
    assert.ok(choose.equals(panel.title()));
    await callback(write(5, 22), "false empty 0");
    await pair(1, 6, shield);
    await callback(write(6, 24), "true ready 2", ["23 0 true"]);
    await callback(write(6, 22), "true ready 3", ["21 0 true"]);
    await callback(write(6, 22, 0), "true ready 2");
    await callback(write(6, 22), "true ready 3", ["21 0 true"]);
    await panel.tap(233, 369);
    await callback([7, 6, 0], "true disconnected 0");
    await callback([3, 7, shield, 1], "true blocked 0");
    await callback([4, 7, shield, 7], "true blocked 0");
    await callback(write(6, 24), "false blocked 0");
    await callback(write(7, 24), "true ready 2", ["23 0 true"]);
    await openPlayer();
    await forget();
    await boot();
    await callback([3, 8, shield, 1], "false empty 0");
    await panel.attach(9, 85, 1);
    console.log("Shield channels stayed independent. Forget survived reboot and preserved the keyboard.");
    process.exit(0);
} catch (error) {
    console.error(error);
    process.exit(1);
}

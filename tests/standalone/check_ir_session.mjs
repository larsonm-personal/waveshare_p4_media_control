// Complete independent path. No desktop equipment service, HA account or
// LAN emitter. The virtual USB volume is replaced between cold boots.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { pack, settle } from "./ir_fixture.mjs";

const [folder, image] = process.argv.slice(2);
const index = pack(6400);
const drive = new Map([["ir/index.bin", index]]);
let room, page;
const ir = (body) => room.api("ir-learning", body);
async function boot(saved) {
    room = await openRoom(folder, image, { saved, drive });
    await room.until(
        () => room.board.ready && room.board.serial.includes("Webmin ready"),
        "IR session boot",
        20000,
    );
    await room.api("login", { password });
    await room.advance(1150);
    await room.api("allow-pairing", { allow: true, password });
    assert.ok(!(await room.api("state")).connected.home_assistant);
}
async function open() {
    page = await ir({ action: "open" });
    assert.equal(page.title, "IR practice");
}
async function choose(...labels) {
    for (const label of labels) {
        const choice = page.choices.indexOf(label);
        assert.notEqual(choice, -1, JSON.stringify(page));
        page = await ir({ action: "choose", revision: page.revision, choice });
    }
}
async function bind(withIndex) {
    await open();
    await choose("Identify");
    page = await settle(room, page);
    if (withIndex) {
        assert.equal(page.title, "Which remote?");
        await choose("Yes", "1. Luma Arc");
        assert.match(page.hint, /model unknown/);
        const timing = room.board.serial.match(
            /IR match us=\d+ heap_before=\d+ heap_min=\d+ local=true current=true/,
        );
        assert.ok(timing, room.board.serial.slice(-500));
        console.log("Mounted", index.length, "bytes.", timing[0]);
    } else {
        assert.equal(page.detail, "No catalog installed");
    }
    await choose("Save Info", "Review", "Confirm", "Back", "Library", "Test", "TV", "Test once");
    assert.equal(page.recordings, 1);
    assert.match(page.hint, /unknown/);
    assert.equal((await ir({ action: "status" })).recordings, 1);
    await choose("Worked", "End");
    const menu = await room.api("remote-settings", {});
    const selected = structuredClone(menu.selected);
    assert.equal(menu.recorder.buttons.length, 1);
    const [{ role, token }] = menu.recorder.buttons;
    assert.equal(role, "tv");
    const tv = selected.remotes.tv;
    tv.mode = "ip_first";
    tv.overrides = { ...tv.overrides, up: { action: { action: "remote.ir" } } };
    tv.ir = { destination: menu.recorder.destination, device: role, commands: { up: token } };
    await room.api("remote-settings", { previous: menu.selected, selected });
    await room.advance(250);
    const saved = room.flash;
    await room.stop();
    drive.delete("ir/index.bin");
    await boot(saved);
    await open();
    assert.match(page.detail, /no USB index/);
    assert.equal(page.recordings, 0);
    await choose("Library");
    assert.match(page.hint, /Worked/);
    await choose("End");
    const { dial } = await room.api("state");
    await room.api("input", {
        version: dial.version,
        revision: dial.handsets.revision,
        handset: "tv",
        x: 240,
        y: 518,
    });
    await room.advance(550);
    await open();
    assert.equal(page.recordings, 1, "Saved handset action did not reach the recorder once");
    await choose("End");
    console.log(
        withIndex
            ? "Identified, approved, bound, removed USB index, rebooted and used once."
            : "No catalog, fresh flash, manual approval, reboot and use passed.",
    );
}
async function cancelMatch() {
    await open();
    await room.advance(220);
    const menu = Buffer.from(room.board.pixels);
    await choose("Identify");
    await room.until(() => room.board.serial.includes("IR match begin"), "encrypted observations", 20000);
    assert.ok(!menu.equals(room.board.pixels));
    const start = room.chip.emulated_us();
    room.board.pointer({ x: 142, y: 227 });
    room.board.pointer(null);
    await room.until(() => menu.equals(room.board.pixels), "Back during matching", 3500);
    console.log("Back to visible menu during matching", room.chip.emulated_us() - start, "guest us");
    await room.until(() => room.board.serial.includes("current=false"), "match revoked", 3500);
    page = await ir({ action: "status" });
    assert.equal(page.title, "IR practice");
    assert.equal(page.recordings, 0);
    await choose("End");
}
try {
    await boot();
    await cancelMatch();
    await bind(true);
    await room.stop();
    drive.clear();
    await boot();
    await bind(false);
} finally {
    await room.stop();
}
process.exit(0);

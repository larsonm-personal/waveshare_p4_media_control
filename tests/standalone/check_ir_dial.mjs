// Turn the emulated physical knob while a volume-capable receiver is connected.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { pack, settle } from "./ir_fixture.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image] = process.argv.slice(2);
const denon = await receiver();
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    drive: new Map([["ir/index.bin", pack(0, true)]]),
    route: (address, port) => (address === host && port === 8080 ? denon.target : undefined),
});
const ir = (body, status) => room.api("ir-learning", body, status);
let page;
function select(label) {
    const choice = page.choices.indexOf(label);
    assert.notEqual(choice, -1, JSON.stringify(page));
    return { action: "choose", revision: page.revision, choice };
}
async function choose(...labels) {
    for (const label of labels) page = await ir(select(label));
}
let taps = 0;
let detents = 0;
async function turn(n) {
    detents += Math.abs(n);
    room.board.turn(n);
    await readDial();
}
async function tap(x, y) {
    ++taps;
    room.board.pointer({ x, y });
    room.board.pointer(null);
    await readDial();
}
async function readDial() {
    await room.advance(300);
    page = await ir({ action: "status" });
    assert.ok(page.active);
    assert.equal(page.recordings, 0);
}
try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "IR dial boot");
    await room.api("login", { password });
    await room.advance(1150);
    await room.api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host, model: "AVR-X3900H" });
    await room.api("volume-limit", { previous: info.volumeLimit, db: -40 });
    await room.advance(900);
    const start = denon.state.db;
    assert.equal((await room.api("state")).readings.denon.db, start);
    page = await ir({ action: "open" });
    await choose("By brand", "Luma", "Luma Arc");
    const stale = select("Back");
    await turn(-1);
    assert.equal(page.title, "Luma Glow");
    await ir(stale, 409);
    await turn(1);
    assert.equal(page.title, "Luma Arc");
    await choose("Back");
    assert.equal(page.title, "Luma");
    await turn(-1);
    assert.equal(page.title, "Vale");
    await turn(1);
    assert.equal(page.title, "Luma");
    await choose("Back", "Back", "Identify");
    page = await settle(room, page);
    const question = page.revision;
    await turn(-2);
    assert.equal(page.revision, question);
    await choose("See profiles");
    // Same starting page and destination. Only physical inputs between
    // them. Exclude approach, return and the fixed settling delays.
    await room.advance(200);
    taps = detents = 0;
    await tap(324, 295); // More
    await tap(142, 227); // Orca Sea
    const path = page.detail;
    assert.equal(path, "TV/Orca/Sea");
    await tap(142, 227); // Next
    await tap(142, 227); // Next
    assert.equal(page.detail, "Stats");
    const touch = Buffer.from(room.board.pixels);
    assert.deepEqual([taps, detents], [4, 0]);
    await choose("Back", "First");
    assert.equal(page.choices[0], "1. Luma Arc");
    const first = select("1. Luma Arc");
    taps = detents = 0;
    await turn(-1);
    assert.equal(page.choices[0], "4. Orca Sea");
    await tap(142, 227);
    assert.equal(page.detail, path);
    await turn(-2);
    assert.equal(page.detail, "Stats");
    assert.deepEqual([taps, detents], [1, 3]);
    assert.ok(touch.equals(room.board.pixels), "Both routes must show the same preview");
    console.log("Same alias from the first results page: 4 taps or 1 tap and 3 detents.");
    await ir(first, 409);
    await turn(1);
    assert.equal(page.detail, "View");
    await turn(-6);
    assert.equal(page.detail, "List");
    await turn(8);
    assert.equal(page.detail, path);
    await choose("Back");
    assert.equal(page.choices[0], "4. Orca Sea");
    await turn(1);
    assert.equal(page.choices[0], "1. Luma Arc");
    // At the first page a turn still cancels the held profile selection.
    await room.advance(200);
    room.board.pointer({ x: 142, y: 227 });
    await room.advance(180);
    await turn(1);
    room.board.pointer(null);
    await room.advance(260);
    page = await ir({ action: "status" });
    assert.equal(page.choices[0], "1. Luma Arc");
    assert.equal(page.recordings, 0);
    await choose("End");
    await room.advance(600);
    assert.deepEqual(denon.state.writes, []);
    assert.equal(denon.state.db, start);
    // Positive control. After leaving the guide a fresh step must work.
    room.board.turn(-1);
    await room.until(() => denon.state.db === start - 0.5, "volume after close", 6000);
    assert.equal(denon.state.writes.length, 1);
    console.log("Brand and result turns, exact Back, held tap cancellation and volume isolation passed.");
} finally {
    await room.stop();
    denon.close();
}
process.exit(0);

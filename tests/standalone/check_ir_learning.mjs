// Exercise the P4 owner and its two surfaces. No optical or LAN IR target.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

import { pack, settle } from "./ir_fixture.mjs";
const [folder, image] = process.argv.slice(2);
const drive = new Map([["ir/index.bin", pack(0, true)]]);
let room = await openRoom(folder, image, { drive });
const other = room.browser();
const api = (body, status) => room.api("ir-learning", body, status);
const status = () => api({ action: "status" });
const open = () => api({ action: "open" });
const unlock = { allow: true, password };
let page;
function select(label) {
    const choice = page.choices.indexOf(label);
    assert.notEqual(choice, -1, JSON.stringify(page));
    return { action: "choose", revision: page.revision, choice };
}
async function choose(label, fields = {}) {
    page = await api({ ...select(label), ...fields });
    assert.doesNotMatch(JSON.stringify(page), /timings|capture_id|boot_id|credential|\bpassword\b/i);
}
async function tap(x, y) {
    room.board.pointer({ x, y });
    room.board.pointer(null);
    await room.advance(300);
}
async function read() {
    await room.advance(150);
    page = await status();
    assert.ok(page.active);
}
try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "IR startup");
    await room.api("login", { password });
    await api({ action: "open" }, 403);
    await room.advance(1150);
    const setup = await room.api("allow-pairing", unlock);
    assert.equal(setup.irPractice, true);
    const before = (await room.api("remote-settings", {})).selected;
    page = await open();
    const stale = select("Identify");
    await choose("Identify");
    await api(stale, 409);
    page = await settle(room, await open());
    assert.match(page.hint, /5 tied/);
    assert.doesNotMatch(JSON.stringify(await room.api("state")), /Orca|1\. Luma Arc|Is there a Guide key/);
    await choose("See profiles");
    const first = select("1. Luma Arc");
    await choose("More");
    await api(first, 409);
    assert.deepEqual(page.choices, ["4. Orca Sea", "5. Sand Sea", "First", "Back", "End"]);
    await room.advance(200);
    await tap(142, 227);
    await read();
    assert.equal(page.detail, "TV/Orca/Sea");
    for (const name of ["View", "Stats", "List"]) {
        await choose("Next");
        assert.equal(page.detail, name);
    }
    await choose("Previous");
    assert.equal(page.detail, "Stats");
    await choose("Save Info");
    assert.deepEqual(page.names, ["Practice", "Info"]);
    await choose("Back");
    assert.equal(page.detail, "Stats");
    await choose("Back");
    await choose("5. Sand Sea");
    assert.equal(page.detail, "TV/Sand/Sea");
    await choose("Next");
    assert.equal(page.detail, "Unnamed");
    await choose("Back");
    await choose("First");
    assert.equal(page.choices[0], "1. Luma Arc");
    assert.equal(page.recordings, 0);
    await choose("Back");
    assert.equal(page.title, "Which remote?");
    await room.advance(200);
    console.log("USB-only profiles, duplicate names, aliases, stale pages and preview isolation passed.");
    const question = Buffer.from(room.board.pixels);
    await tap(324, 227);
    await read();
    assert.match(page.hint, /No Guide/);
    await choose("Back");
    await choose("Skip");
    assert.match(page.hint, /Skipped Guide/);
    await choose("Back");
    await room.until(() => question.equals(room.board.pixels), "Guide question displayed", 1500);
    await tap(142, 227);
    await read();
    assert.equal(page.detail, "Is there a Play key?");
    assert.match(page.hint, /2 left after Guide/);
    const followUp = select("Yes");
    await choose("See profiles");
    assert.deepEqual(page.choices, ["1. Luma Arc", "2. Luma Glow", "Back", "End"]);
    await choose("Back");
    await api(followUp, 409);
    assert.equal(page.detail, "Is there a Play key?");
    await choose("No such key");
    assert.equal(page.detail, "Is there a Mute key?");
    await choose("Skip");
    assert.deepEqual(page.choices, ["1. Luma Arc", "2. Luma Glow", "Back", "End"]);
    await choose("Back");
    await choose("Back");
    assert.equal(page.detail, "Is there a Play key?");
    await choose("Yes");
    assert.equal(page.title, "Possible profile");
    assert.equal(page.recordings, 0);
    await choose("1. Luma Arc");
    assert.match(page.hint, /model unknown/);
    await choose("End");
    console.log("Dial, reconnect, stale request, follow-up questions and wrong-answer recovery passed.");

    page = await open();
    for (const label of ["Samples", "Unknown", "Identify"]) await choose(label);
    page = await settle(room, page);
    assert.equal(page.detail, "No shared profile");
    await choose("Save Info");
    await choose("Review", { remote: "  ", button: "Info" });
    assert.match(page.hint, /Check both names/);
    await choose("Review", { remote: "StudyPanel", button: "Info" });
    assert.equal(page.detail, "StudyPanel / Info");
    assert.equal(page.hint, "Bindings disabled: 0");
    const confirm = select("Confirm");
    await room.advance(200);
    await tap(324, 227);
    await read();
    assert.equal(page.title, "Library updated");
    await api(confirm, 409);
    await choose("End");
    page = await open();
    for (const label of ["Samples", "No catalog", "By brand", "Learn one"]) await choose(label);
    page = await settle(room, page);
    await choose("Save Info");
    await choose("Review", { remote: "studypanel", button: "Info" });
    assert.match(page.hint, /already exists/);
    await choose("Review", { remote: "DenPanel", button: "Info" });
    await choose("Confirm");
    assert.equal(page.title, "Library updated");
    await choose("End");
    const settings = await room.api("remote-settings", {});
    assert.deepEqual(settings.selected, before);
    console.log("No-match manual save, absent pack and unchanged assignments passed.");

    page = await open();
    await choose("By brand");
    await choose("Luma");
    await choose("Luma Glow");
    assert.match(page.hint, /No press evidence/);
    const old = select("Back");
    await other("login", { password });
    await other("ir-learning", { action: "status" }, 403);
    await room.advance(1100);
    await other("allow-pairing", unlock);
    await api(old, 403);
    assert.deepEqual(await other("ir-learning", { action: "status" }), { active: false });
    await other("ir-learning", { action: "open" });
    await other("ir-learning", old, 409);
    await other("allow-pairing", { allow: false });
    console.log("Browse, setup takeover and stale session rejection passed.");
    // A dial-only visit works with setup locked. It cannot be inspected by the phone.
    const { dial } = await room.api("dial");
    await room.api("input", { version: dial.version, page: "network" });
    await room.advance(500);
    const home = Buffer.from(room.board.pixels);
    await tap(233, 289);
    assert.ok(!home.equals(room.board.pixels), "Network access");
    await tap(233, 359);
    const options = Buffer.from(room.board.pixels);
    await tap(345, 219);
    assert.ok(!options.equals(room.board.pixels), "Enter local practice");
    const practice = Buffer.from(room.board.pixels);
    assert.ok(!practice.equals(home));
    await api({ action: "status" }, 403);
    await tap(324, 227);
    assert.ok(!practice.equals(room.board.pixels));
    await tap(142, 227);
    await room.until(
        () => practice.equals(room.board.pixels),
        "Back should return to the practice menu",
        1500,
    );
    await tap(309, 363);
    await room.advance(400);
    assert.ok(!practice.equals(room.board.pixels));
    console.log("Local-only IR visit kept private.");

    const saved = room.flash;
    for (const data of [
        saved.nvs,
        saved.remotes,
        ...drive.values(),
        room.board.serial,
        JSON.stringify(await room.api("state")),
        JSON.stringify(settings),
    ]) {
        assert.doesNotMatch(data.toString(), /StudyPanel|DenPanel|494,-3606,494/);
    }
    await room.stop();
    room = await openRoom(folder, image, { drive, saved });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "IR reboot");
    await room.api("login", { password });
    await room.advance(1150);
    await room.api("allow-pairing", unlock);
    page = await open();
    await choose("Library");
    assert.equal(page.detail, "StudyPanel / Info");
    assert.match(page.hint, /Candidate/);
    await choose("Next");
    assert.equal(page.detail, "DenPanel / Info");
    await choose("Edit");
    await choose("Delete");
    const cancelled = select("Confirm");
    await choose("Cancel");
    await api(cancelled, 409);
    assert.equal(page.title, "Edit button");
    await choose("Rename");
    assert.deepEqual(page.names, ["DenPanel", "Info"]);
    await choose("Review", { remote: "DenPanel", button: "Guide" });
    await choose("Confirm");
    await choose("Back");
    await choose("Library");
    await choose("Next");
    assert.equal(page.detail, "DenPanel / Guide");
    await choose("Edit");
    await choose("Replace");
    await choose("Listen");
    page = await settle(room, page);
    assert.equal(page.title, "Replace frame?");
    await choose("Confirm");
    assert.equal(page.title, "Library updated");
    await choose("Back");
    await choose("Library");
    await choose("Edit");
    await choose("Delete");
    assert.equal(page.detail, "StudyPanel / Info");
    await choose("Confirm");
    await choose("Back");
    await choose("Library");
    assert.equal(page.title, "Button 1 of 1");
    assert.equal(page.detail, "DenPanel / Guide");
    await choose("End");
    console.log("Two private remotes survived reboot. Rename, cancel, replace and delete passed.");
} finally {
    await room.stop();
}
process.exit(0);

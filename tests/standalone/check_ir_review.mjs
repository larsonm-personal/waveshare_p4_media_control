// The only destination is a recorder inside the P4. No HA or live emitter.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { settle } from "./ir_fixture.mjs";
const [folder, image] = process.argv.slice(2);
const drive = new Map();
let room, page;
const settings = (form = {}, status) => room.api("remote-settings", form, status);
const ir = (body, status) => room.api("ir-learning", body, status);
async function boot(saved) {
    room = await openRoom(folder, image, { drive, saved });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "recorder boot");
    await room.api("login", { password });
    await room.advance(1150);
    await room.api("allow-pairing", { allow: true, password });
}
async function open() {
    page = await ir({ action: "open" });
}
function select(label) {
    const choice = page.choices.indexOf(label);
    assert.notEqual(choice, -1, JSON.stringify(page));
    return { action: "choose", revision: page.revision, choice };
}
async function steps(...labels) {
    for (const label of labels) page = await ir(select(label));
}
async function up() {
    const { dial } = await room.api("state");
    await room.api("input", {
        version: dial.version,
        revision: dial.handsets.revision,
        handset: "tv",
        x: 240,
        y: 518,
    });
    await room.advance(550);
}
// Two different capture IDs produce the same raw Info waveform. Changing
// the name must neither transfer a success nor hide an unresolved attempt.
async function checkAlias() {
    await open();
    await steps("Library", "Test", "TV", "Test once", "Worked", "End");
    const menu = await settings();
    const [{ token }] = menu.recorder.buttons;
    const selected = structuredClone(menu.selected);
    const tv = selected.remotes.tv;
    tv.mode = "ir_only";
    tv.ir = { destination: menu.recorder.destination, device: "tv", commands: { up: token } };
    await settings({ previous: menu.selected, selected });

    await open();
    const start = page.recordings;
    await steps("Learn one");
    page = await settle(room, page);
    await steps("Save Info");
    page = await ir({ ...select("Review"), remote: "Spare", button: "Display" });
    await steps("Confirm", "Back", "Library", "Next", "Test");
    assert.match(page.hint, /TV 1, Shield 0/);
    await steps("Shield");
    assert.doesNotMatch(page.hint, /Drops/);
    await steps("Cancel", "TV");
    assert.match(page.hint, /Drops 1 binding/);
    await steps("Cancel", "End");
    assert.deepEqual((await settings()).recorder.buttons, menu.recorder.buttons);
    await up();
    await open();
    assert.equal(page.recordings, start + 1);
    await steps("Library", "Next", "Test", "TV", "Test once");
    assert.equal(page.recordings, start + 2);
    assert.match(page.hint, /unknown/);

    // Lose power before any observation, then try the stored assignment.
    const saved = room.flash;
    await room.stop();
    await boot(saved);
    assert.deepEqual((await settings()).recorder.buttons, []);
    await up();
    await open();
    assert.equal(page.recordings, 0);
    await steps("Library");
    assert.match(page.hint, /Retest required/);
    await steps("Next");
    assert.equal(page.detail, "Spare / Display");
    assert.match(page.hint, /Unknown/);
    await steps("Edit", "Delete", "Confirm", "Back", "Library", "Test", "TV", "Test once", "Worked", "End");
    const fresh = await settings();
    assert.notEqual(fresh.recorder.buttons[0].token, token);
    await up();
    await open();
    assert.equal(page.recordings, 1, "A successful retest cannot revive the original assignment");
    await steps("End");
    const rebound = structuredClone(fresh.selected);
    rebound.remotes.tv.ir.commands.up = fresh.recorder.buttons[0].token;
    await settings({ previous: fresh.selected, selected: rebound });
    await up();
    await open();
    assert.equal(page.recordings, 2, "Only a fresh assignment can issue a new press");
    await steps("End");
    console.log("Cancelled alias, interrupted test, reboot, deletion and explicit reassignment passed.");
}
try {
    await boot();
    await open();
    await steps("Learn one");
    page = await settle(room, page);
    await steps("Save Info", "Review", "Confirm", "Back", "Library", "Test", "TV");
    assert.match(page.title, /Info .*Recorder/);
    assert.match(page.hint, /power/);
    const send = select("Test once");
    await ir(send); // Discard the response, reconnect and try the stale request.
    await ir(send, 409);
    await open();
    assert.equal(page.recordings, 1);
    assert.equal(page.title, "Did Info open?");
    assert.equal((await ir({ action: "status" })).recordings, 1);
    assert.ok(!page.choices.includes("Back"));
    const saved = room.flash;
    await room.stop();
    await boot(saved);
    await open();
    await steps("Library");
    assert.equal(page.recordings, 0);
    assert.match(page.hint, /Unknown/);
    await steps("End");
    assert.deepEqual((await settings()).recorder.buttons, []);
    console.log("Lost response, stale tap, refresh and reboot produced no replay.");

    await open();
    await steps("Library");
    for (const result of ["Wrong effect", "No effect", "Unknown", "Worked"]) {
        await steps("Test", "Shield", "Cancel", "TV", "Test once", result);
        assert.ok(page.hint.includes(result), JSON.stringify(page));
    }
    assert.equal(page.recordings, 4);
    await steps("End");
    const menu = await settings();
    assert.equal(menu.recorder.buttons.length, 1);
    const [{ role, token }] = menu.recorder.buttons;
    assert.equal(role, "tv");
    const selected = structuredClone(menu.selected);
    const tv = selected.remotes.tv;
    tv.ir = { destination: menu.recorder.destination, device: "tv", commands: { up: token } };
    tv.mode = "ip_first";
    const apply = { previous: menu.selected, selected };
    await settings(apply, 400); // Up is not Info.
    tv.mode = "ir_only";
    tv.ir.device = "shield";
    await settings(apply, 400);
    tv.ir.device = "tv";
    tv.ir.commands = { power: token };
    await settings(apply, 400);
    tv.ir.commands = { up: token };
    await settings(apply);
    await up();
    await open();
    assert.equal(page.recordings, 5, "Manual press reached recorder once");
    await steps("Library", "Edit", "Delete");
    assert.match(page.hint, /disabled: 1/);
    await steps("Cancel", "Back", "Test");
    assert.match(page.hint, /disables 1/);
    await steps("Shield", "Test once", "Worked", "End");
    const next = await settings();
    assert.equal(next.recorder.buttons[0].role, "shield");
    assert.notEqual(next.recorder.buttons[0].token, token);
    await up();
    await open();
    assert.equal(page.recordings, 6, "Old TV assignment must remain unavailable");
    await steps("End");
    await settings({ previous: next.selected, selected }, 409);
    await settings({ previous: next.selected, selected: menu.selected });
    assert.deepEqual((await settings()).selected, menu.selected);
    console.log("Observation, power guard, assignment, route invalidation and restore passed.");
    await checkAlias();
} finally {
    await room.stop();
}
process.exit(0);

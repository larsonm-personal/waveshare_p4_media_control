// Exercise the real P4 reader with independent snapshots cut at the bank
// and selector boundaries. Never read or write the developer's flash.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const capacity = 128 * 1024;
const copyFiles = (files) => new Map([...files].map(([name, data]) => [name, Buffer.from(data)]));
let room;
async function boot(saved, drive) {
    if (room) await room.stop();
    room = await openRoom(folder, image, { saved, drive });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    return (await room.api("remote-settings", {})).selected;
}
const active = (n) => assert.match(room.board.serial, new RegExp("Remote pack active " + n + "\\b"));
try {
    const drive = new Map();
    const approved = await boot(undefined, drive);
    const old = room.flash;
    const originals = copyFiles(drive);
    active(1);
    assert.equal(old.remotes.length, 2 * capacity);
    const next = structuredClone(approved);
    // Same target ID and artwork revision. Changing the filter replaces
    // the physical bytes without changing either public identifier.
    next.remotes.tv.hide_tags = ["broadcast_tv"];
    next.remote_min_button_px = 64;
    await room.api("remote-settings", { previous: approved, selected: next });
    const committed = room.flash;
    active(0);
    assert.ok(old.remotes.subarray(capacity).equals(committed.remotes.subarray(capacity)));
    assert.ok(!committed.remotes.subarray(0, capacity).equals(old.remotes.subarray(capacity)));
    const edited = copyFiles(drive);
    for (const n of [0, 4096, capacity]) {
        const remotes = Buffer.from(old.remotes);
        remotes.fill(0xff, 0, capacity);
        committed.remotes.copy(remotes, 0, 0, n);
        assert.deepEqual(await boot({ nvs: old.nvs, remotes }, copyFiles(originals)), approved);
        active(1);
        assert.doesNotMatch(room.board.serial, /recovered previous|Remote pack active 0/);
    }
    assert.deepEqual(await boot(committed, copyFiles(edited)), next);
    active(0);
    for (const fault of ["missing", "damaged", "wrong"]) {
        const remotes = Buffer.from(committed.remotes);
        if (fault === "missing") remotes.fill(0xff, 0, capacity);
        if (fault === "damaged") remotes[256] ^= 1;
        if (fault === "wrong") old.remotes.copy(remotes, 0, capacity, 2 * capacity);
        const files = copyFiles(edited);
        assert.deepEqual(await boot({ nvs: committed.nvs, remotes }, files), approved, fault);
        assert.match(room.board.serial, /recovered previous approval/);
        assert.doesNotMatch(room.board.serial, /Remote pack active 0/);
        active(1);
        // In particular, do not silently reapply the files for the failed bank.
        assert.deepEqual(files, edited);
        assert.ok(room.flash.remotes.equals(remotes));
        const tv = (await room.api("remote-view", {})).profiles.tv;
        assert.ok(tv.buttons.some((button) => button.label === "TV Guide"));
        assert.ok(!tv.buttons.some((button) => button.label === "Netflix"));
    }
    // Repair the damaged slot with the same drawing but a different
    // display setting. A subsequent reboot must load the new selection.
    const repaired = structuredClone(next);
    repaired.remote_min_button_px = 65;
    const kept = room.drive;
    await room.api("remote-settings", { previous: approved, selected: repaired });
    assert.deepEqual(await boot(room.flash, kept), repaired);
    assert.doesNotMatch(room.board.serial, /recovered previous/);
    active(0);
    console.log(
        "P4 recovered the approved bank after a cut, a missing pack, corruption and a valid wrong pack.",
    );
    // Neither selector can open its pack. A local edit must not crash the
    // controller task, write over the failed data or claim success.
    const broken = { nvs: committed.nvs, remotes: Buffer.alloc(2 * capacity, 0xff) };
    const untouched = copyFiles(edited);
    await boot(broken, untouched);
    assert.match((await room.api("state")).remoteError, /storage/);
    const view = await room.api("dial");
    await room.api("input", { version: view.dial.version, page: "settings" });
    await room.advance(280);
    room.board.pointer({ x: 233, y: 143 });
    room.board.pointer(null);
    await room.advance(520);
    room.board.turn(-24);
    await room.until(() => room.board.serial.includes("Settings not saved."), "failed local save");
    await room.advance(350);
    const failed = await room.api("state");
    assert.ok(failed.dial.commands.length);
    assert.match(failed.message, /not saved/);
    assert.equal(failed.dial.page, "settings");
    assert.deepEqual(untouched, edited);
    assert.deepEqual(room.flash.remotes, broken.remotes);
    console.log("Unavailable storage left the dial and Webmin responsive. Local save was refused.");
    await room.stop();
    process.exit(0);
} catch (error) {
    console.error(error, room?.board.serial.slice(-1000));
    process.exit(1);
}

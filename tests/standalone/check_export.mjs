// The firmware has already committed the approved wheel when the public
// drive rejects an export. Reboot with the original stale bytes still there.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
const source = "pages/shortcuts.jsonc";
let reject = false;
let attempts = 0;
async function boot(saved) {
    const room = await openRoom(folder, image, {
        saved,
        drive,
        acceptWrite(changes) {
            if (!reject || !changes.has(source)) return true;
            ++attempts;
            return false;
        },
    });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
    return room;
}

let room = await boot();
try {
    const original = Buffer.from(drive.get(source));
    const { revision, pages } = await room.api("buttons");
    pages.shortcuts = [{ key: "h", mods: ["ctrl"], bind: "mute" }];
    const edit = { action: "apply", revision, draft: JSON.stringify(pages) };
    reject = true;
    const response = await room.http("/api/buttons", edit);
    await room.advance(350);
    assert.equal(attempts, 1);
    assert.deepEqual(drive.get(source), original);
    const state = await room.api("state");
    const approved = await room.api("buttons");
    assert.deepEqual(approved.pages.shortcuts, pages.shortcuts);
    const denied = room.flash;
    const restart = async () => {
        const saved = room.flash;
        await room.stop();
        room = await boot(saved);
        const current = await room.api("buttons");
        assert.deepEqual(current.pages.shortcuts, pages.shortcuts, "lost approved shortcut");
    };
    await restart();
    assert.equal(response.status, 200);
    assert.match(state.remoteError, /USB/);
    assert.equal(state.dial.shortcuts, true);
    assert.match((await room.api("state")).remoteError, /USB/);
    assert.deepEqual(drive.get(source), original);
    reject = false;
    await restart();
    assert.notDeepEqual(drive.get(source), original);
    assert.equal((await room.api("state")).remoteError, "");
    // Revisit the same interruption, this time with a genuine USB edit.
    const user = Buffer.from(drive.get(source).toString().replace('"mute"', '"play"'));
    assert.notDeepEqual(user, drive.get(source));
    drive.set(source, user);
    await room.stop();
    room = await boot(denied);
    assert.equal((await room.api("buttons")).pages.shortcuts[0].bind, "play");
    assert.deepEqual(drive.get(source), user);
    console.log("Lost USB export retained the approved shortcut. Retry respected a later USB edit.");
} finally {
    await room.stop();
}
process.exit(0);

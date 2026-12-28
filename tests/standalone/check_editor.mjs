// Exercise the button editor through the same HTTPS interface as a phone.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
async function boot(saved) {
    const room = await openRoom(folder, image, { saved, drive });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
    return room;
}

let room = await boot();
try {
    const { revision, pages } = await room.api("buttons");
    const submit = (action, draft, status) =>
        room.api("buttons", { action, revision, draft: JSON.stringify(draft) }, status);
    const home = "pages/home.jsonc";
    const template = "pages/home.template.jsonc";
    const original = Buffer.from(drive.get(home));
    const factory = Buffer.from(drive.get(template));
    const draft = structuredClone(pages);
    draft.home.center = "invalid example";
    await submit("apply", draft, 400);
    draft.home.center = pages.home.center;
    [draft.home.left, draft.home.right] = [pages.home.right, pages.home.left];
    const before = await room.api("state");
    const preview = await submit("preview", draft);
    assert.ok(preview.Home.length && preview.Viewer.length);
    assert.deepEqual((await room.api("state")).dial, before.dial);
    assert.deepEqual(drive.get(home), original);
    await submit("apply", draft);
    await submit("apply", pages, 409);
    assert.notDeepEqual(drive.get(home), original);
    assert.deepEqual(drive.get(template), factory);
    const saved = room.flash;
    await room.stop();
    room = await boot(saved);
    const current = await room.api("buttons");
    assert.equal(current.pages.home.right, pages.home.left);
    assert.equal(current.pages.home.left, pages.home.right);
    console.log(
        "Page preview left the live dial untouched. Invalid and stale edits were rejected. Approved buttons survived reboot.",
    );
} finally {
    await room.stop();
}
// The emulated IP stack owns timers for the lifetime of its process.
process.exit(0);

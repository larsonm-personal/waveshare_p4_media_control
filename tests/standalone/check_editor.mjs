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
    // Save the factory timeout by touching the dial. A pending editor
    // opened before that local save must not replace even an unrelated page.
    const earlier = await room.api("buttons");
    const display = () => drive.get("display.jsonc").toString();
    assert.match(display(), /"dark_after_seconds": 60\b/);
    const tap = async (x, y) => {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(520);
    };
    const start = await room.api("dial");
    await room.api("input", { page: "settings", version: start.dial.version });
    await room.advance(260);
    await tap(233, 143);
    room.board.turn(-24);
    await room.advance(840);
    await tap(233, 263);
    await room.until(() => /"dark_after_seconds": 120\b/.test(display()), "live screen timeout save", 6500);
    await room.api(
        "buttons",
        { action: "apply", revision: earlier.revision, draft: JSON.stringify(earlier.pages) },
        409,
    );
    const { revision, pages } = await room.api("buttons");
    assert.notEqual(earlier.revision, revision);
    const back = await room.api("dial");
    await room.api("input", { page: "home", version: back.dial.version });
    await room.advance(250);
    const submit = (action, draft, status) =>
        room.api("buttons", { action, revision, draft: JSON.stringify(draft) }, status);
    const home = "pages/home.jsonc";
    const template = "pages/home.template.jsonc";
    const original = Buffer.from(drive.get(home));
    const factory = Buffer.from(drive.get(template));
    const source = "pages/shortcuts.jsonc";
    const empty = Buffer.from(drive.get(source));
    assert.deepEqual(pages.shortcuts, []);
    const draft = structuredClone(pages);
    draft.shortcuts = [{ key: "h", mods: ["ctrl"], bind: "mute" }];
    draft.home.center = "invalid example";
    await submit("apply", draft, 400);
    draft.home.center = pages.home.center;
    [draft.home.left, draft.home.right] = [pages.home.right, pages.home.left];
    const before = await room.api("state");
    const variants = structuredClone(draft);
    variants.home.by_scene = { missing: { center: "pause" } };
    await submit("preview", variants, 400);
    const overrides = ["disc", "shield", "roku", "phone"];
    variants.home.by_scene = Object.fromEntries(overrides.map((id) => [id, { center: "pause" }]));
    const encoded = JSON.stringify(variants);
    const full = encoded + " ".repeat(16384 - Buffer.byteLength(encoded));
    const request = { action: "preview", revision, draft: full };
    await room.api("buttons", { ...request, draft: full + " " }, 400);
    const preview = await room.api("buttons", request);
    for (const title of ["Home", "Viewer", "Network", ...overrides.map((id) => "Home / " + id)]) {
        assert.equal(preview[title].length, 1, title);
        assert.ok(preview[title][0].length, title);
    }
    assert.ok(preview.Settings.length > 1);
    assert.equal((await room.api("buttons")).revision, revision);
    assert.deepEqual((await room.api("state")).dial, before.dial);
    assert.deepEqual(drive.get(home), original);
    assert.deepEqual(drive.get(source), empty);
    await submit("apply", draft);
    assert.notDeepEqual(drive.get(source), empty);
    const updated = await room.api("buttons");
    assert.deepEqual(updated.pages.shortcuts, draft.shortcuts);
    draft.shortcuts[0].bind = "play";
    await room.api("buttons", { action: "apply", revision: updated.revision, draft: JSON.stringify(draft) });
    await submit("apply", pages, 409);
    assert.notDeepEqual(drive.get(home), original);
    assert.deepEqual(drive.get(template), factory);
    const saved = room.flash;
    await room.stop();
    // Ensure the public files cannot mask a lost selection in protected flash.
    for (const path of [home, source, "display.jsonc"]) drive.delete(path);
    room = await boot(saved);
    assert.match(display(), /"dark_after_seconds": 120\b/);
    const current = await room.api("buttons");
    assert.deepEqual(current.pages.shortcuts, draft.shortcuts);
    assert.equal(current.pages.home.right, pages.home.left);
    assert.equal(current.pages.home.left, pages.home.right);
    console.log(
        "Local 60 to 120 s timeout and shortcut recovered from flash. Page preview left the live dial untouched. Invalid and stale edits were rejected. Approved buttons and the changed first shortcut survived reboot.",
    );
} finally {
    await room.stop();
}
// The emulated IP stack owns timers for the lifetime of its process.
process.exit(0);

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

// The file and the active dial can diverge even when flash is intact.
function checkTimers(dial) {
    assert.equal(dial.page, "settings");
    for (const label of ["2 min", "8 h"]) {
        assert.ok(
            dial.commands.some((row) => row[0] === "text" && row[4] === label),
            "Missing timer on dial: " + label,
        );
    }
}

let room = await boot();
try {
    // Save the factory timeout by touching the dial. A pending editor
    // opened before that local save must not replace even an unrelated page.
    const earlier = await room.api("buttons");
    const display = () => drive.get("display.jsonc").toString();
    assert.match(display(), /"dark_after_seconds": 60\b/);
    assert.match(display(), /"deep_sleep_after_minutes": 240\b/);
    const tap = async (x, y) => {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(520);
    };
    const start = await room.api("dial");
    await room.api("input", { page: "settings", version: start.dial.version });
    await room.advance(260);
    // A turn at the top cannot move the list. The held timeout row must
    // still lose its feedback before release, without changing the timer.
    const top = Buffer.from(room.board.pixels);
    room.board.pointer({ x: 233, y: 143 });
    await room.advance(180);
    assert.ok(!top.equals(room.board.pixels), "Missing timeout press feedback");
    room.board.turn(1);
    await room.advance(220);
    assert.ok(top.equals(room.board.pixels), "A turn left the press feedback visible");
    room.board.pointer(null);
    await room.advance(220);
    assert.ok(top.equals(room.board.pixels), "Release after turning changed a setting");
    await tap(233, 143);
    await tap(233, 203);
    checkTimers((await room.api("dial")).dial);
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
    // Follow belongs to the dial publication. Changing it must commit
    // just the keypad preference even when no display option changed.
    const keypad = "pages/keypad.jsonc";
    const beforeFollow = await room.api("buttons");
    assert.equal(beforeFollow.pages.keypad.keyboard, "follow player");
    const setFollow = async (follow) => {
        const { dial } = await room.api("dial");
        const saved = await room.api("input", { version: dial.version, follow });
        assert.equal(saved.message, "Settings saved.");
        assert.equal(saved.dial.follow, follow);
        const expected = follow ? "follow player" : "off";
        assert.equal((await room.api("buttons")).pages.keypad.keyboard, expected);
        assert.ok(drive.get(keypad).toString().includes(`"keyboard": "${expected}"`));
    };
    await setFollow(false);
    await room.api(
        "buttons",
        { action: "apply", revision: beforeFollow.revision, draft: JSON.stringify(beforeFollow.pages) },
        409,
    );
    const saved = room.flash;
    await room.stop();
    // Ensure the public files cannot mask a lost selection in protected flash.
    for (const path of [home, source, keypad, "display.jsonc"]) drive.delete(path);
    room = await boot(saved);
    assert.match(display(), /"dark_after_seconds": 120\b/);
    assert.match(display(), /"deep_sleep_after_minutes": 480\b/);
    const { dial } = await room.api("dial");
    await room.api("input", { page: "settings", version: dial.version });
    await room.advance(260);
    checkTimers((await room.api("dial")).dial);
    const current = await room.api("buttons");
    assert.equal(current.pages.keypad.keyboard, "off");
    assert.equal((await room.api("dial")).dial.follow, false);
    await setFollow(true);
    assert.deepEqual(current.pages.shortcuts, draft.shortcuts);
    assert.equal(current.pages.home.right, pages.home.left);
    assert.equal(current.pages.home.left, pages.home.right);
    console.log(
        "Both timers appeared on the dial after reboot. Shortcut and keypad preference recovered from flash. Page preview left the live dial untouched. Invalid and stale edits were rejected. Approved buttons and the changed first shortcut survived reboot.",
    );
} finally {
    await room.stop();
}
// The emulated IP stack owns timers for the lifetime of its process.
process.exit(0);

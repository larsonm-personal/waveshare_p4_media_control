import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const disc = "panasonic-n2qaya000217";
const path = "remotes/" + disc + "/";
const edit = Buffer.from("Unfinished draft");
const other = "remotes/lg-mr23gn-us/profile.jsonc";
const drive = new Map([
    [path + "face.svg", edit],
    [other, edit],
]);
let room;
async function boot(saved) {
    room = await openRoom(folder, image, { drive, saved });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
    await room.api("remote-settings", {}, 403);
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    return room.api("remote-settings", {});
}

try {
    const menu = await boot();
    assert.equal(menu.profiles.length, 4);
    assert.deepEqual(menu.selected, menu.defaults);
    const tv = menu.profiles.find((p) => p.id === menu.selected.remotes.tv.profile);
    assert.ok(tv.buttons.find((key) => key.id === "netflix").tags.includes("app_shortcut"));
    assert.deepEqual(menu.selected.remotes.tv.hide_tags, ["app_shortcut"]);
    assert.ok(tv.picture.startsWith("data:image/svg+xml;base64,"));
    const original = menu.originals[disc];
    const selected = structuredClone(menu.selected);
    selected.remote_min_button_px = 64;
    selected.remotes.disc = { profile: disc, revision: original.profile.revision, mode: "ip_only" };
    selected.remotes.tv.hide_tags = ["broadcast_tv"];
    selected.remotes.disc.hide_tags = ["numeric_keypad", "disc_specific"];
    const request = { previous: menu.selected, selected, restore: { [disc]: "stale" } };
    await room.api("remote-settings", request, 409);
    assert.deepEqual(drive.get(path + "face.svg"), edit);
    request.restore[disc] = original.version;
    selected.remotes.disc.revision += 1;
    await room.api("remote-settings", request, 400);
    assert.deepEqual(drive.get(path + "face.svg"), edit);
    selected.remotes.disc.revision = original.profile.revision;
    const saved = await room.api("remote-settings", request);
    assert.ok(saved.dial.handsets.roles.includes("disc"));
    await room.api("remote-settings", request, 409);
    const view = await room.api("remote-view", {});
    const shown = view.profiles.tv.buttons.map((key) => key.label);
    assert.ok(shown.includes("Netflix") && !shown.includes("TV Guide"));
    assert.equal(shown.length, tv.buttons.length - 3);
    assert.equal(view.profiles.disc.buttons.length, original.profile.buttons.length - 12);
    const svg = Buffer.from(view.profiles.disc.picture.split(",")[1], "base64").toString();
    assert.doesNotMatch(svg, /key-1"|key-eject|OPEN\/CLOSE|TOP MENU/);
    assert.match(svg, /key-play/);
    assert.equal(view.profiles.tv.image.height, tv.image.height);
    const compact = view.profiles.disc;
    assert.equal(compact.image.height, original.profile.image.height - 328);
    assert.equal(original.profile.image.height, 1588);
    assert.match(svg, /viewBox="0 0 480 1260"/);
    assert.match(svg, /y="1170"[^>]*>Panasonic</);
    assert.match(svg, /y="1208"[^>]*>N2QAYA000217</);
    const before = original.profile.buttons.find((b) => b.id === "select");
    const after = compact.buttons.find((b) => b.label === before.label);
    assert.deepEqual(
        after.polygon,
        before.polygon.map(([x, y]) => [x, y - 328]),
    );
    assert.ok(drive.has(path + "profile.jsonc"));
    assert.deepEqual(drive.get(other), edit);
    assert.match(drive.get("display.jsonc").toString(), /"remote_min_button_px": 64/);
    // Use the installed pair on the display as well as in the browser.
    // This button has moved across a removed row. A mismatched original
    // profile would highlight a different key (or an empty region).
    const tap = async (x, y) => {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(650);
    };
    const read = async () => (await room.api("state")).dial;
    await tap(307, 75);
    assert.equal((await read()).page, "handsets");
    await tap(133, 333);
    const panel = await read();
    assert.equal(panel.panel_role, "disc");
    const center = [240, 912 - 328];
    const position = {
        role: "disc",
        revision: panel.handsets.revision,
        view: { x: center[0] / compact.image.width, y: center[1] / compact.image.height, scale: 1 },
    };
    await room.api("remote-position", position);
    const art = (frame) => frame.commands.find((c) => c[0] === "handset");
    const current = await read();
    const [, left, top, width, , role] = art(current);
    assert.equal(role, "disc");
    const project = ([x, y]) => [
        left + Math.round(x * (width / compact.image.width)),
        top + Math.round(y * (width / compact.image.width)),
    ];
    const [x, y] = project(center);
    assert.ok(x >= 100 && x < 366 && y >= 100 && y < 366);
    room.board.pointer({ x, y });
    await room.advance(230);
    const held = await read();
    assert.deepEqual(art(held)[6], after.polygon.map(project));
    const selectedKeys = (frame) => frame.output.filter((line) => line.includes("disc / select"));
    assert.equal(selectedKeys(held).length, 0);
    room.board.pointer(null);
    await room.advance(600);
    const released = await read();
    assert.equal(selectedKeys(released).length, 1, JSON.stringify(released.output.slice(-3)));
    assert.match(selectedKeys(released)[0], /API unavailable/);
    await room.advance(600);
    assert.equal(selectedKeys(await read()).length, 1);
    await tap(137, 77);
    assert.equal((await read()).page, "home");
    await tap(307, 75);
    await tap(133, 333);
    const reopened = await read();
    assert.equal(reopened.panel_role, "disc");
    assert.deepEqual(art(reopened).slice(1, 6), art(current).slice(1, 6));
    await tap(137, 77);
    console.log("Compacted outline, release, denied key and retained viewport matched the selected map.");
    const flash = room.flash;
    await room.stop();
    const loaded = await boot(flash);
    assert.deepEqual(loaded.selected, selected);
    assert.deepEqual((await room.api("remote-view", {})).profiles.disc, compact);
    const fromDisk = await read();
    assert.deepEqual(fromDisk.handsets.views.disc, position.view);
    assert.deepEqual(Object.keys(compact.buttons[0]).sort(), ["label", "polygon"]);
    assert.equal(compact.image.source, original.profile.image.source);
    assert.equal(compact.image.reference, original.profile.image.reference);
    assert.equal(loaded.originals[disc], undefined);
    assert.ok(loaded.originals["lg-mr23gn-us"]);
    console.log("Webmin handset menu, per-pair repair, stale edit, zoom and button choices survived reboot.");
    // Repack the same ID and public revision under a different visibility
    // filter. Old coordinates and saved positions belong to the old drawing.
    const previous = fromDisk.handsets.revision;
    const resume = { ...position, revision: previous };
    await room.api("remote-position", { ...resume, view: { x: true, y: 0.5, scale: 1 } }, 400);
    const expanded = structuredClone(loaded.selected);
    expanded.remotes.disc.hide_tags = ["numeric_keypad"];
    const updated = await room.api("remote-settings", { previous: loaded.selected, selected: expanded });
    const next = updated.dial.handsets;
    assert.notEqual(next.revision, previous);
    assert.equal(next.views.disc, undefined);
    assert.ok(next.roles.includes("disc"));
    await room.api("remote-position", resume, 409);
    const stale = {
        version: updated.dial.version,
        handset: "disc",
        revision: previous,
        x: center[0],
        y: center[1],
    };
    await room.api("input", stale, 409);
    const latest = (await room.api("remote-view", {})).profiles.disc;
    assert.ok(latest.buttons.length > compact.buttons.length);
    assert.notEqual(latest.image.sha256, compact.image.sha256);
    assert.equal(selectedKeys(await read()).length, 0);
    console.log("A new drawing under the same public revision refused the old view and tap.");
    process.exit(0);
} catch (error) {
    console.error(error, room?.board.serial.slice(-1300));
    process.exit(1);
}

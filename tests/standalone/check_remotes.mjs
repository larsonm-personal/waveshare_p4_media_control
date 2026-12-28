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
    const flash = room.flash;
    await room.stop();
    const loaded = await boot(flash);
    assert.deepEqual(loaded.selected, selected);
    assert.deepEqual((await room.api("remote-view", {})).profiles.disc, compact);
    assert.equal(loaded.originals[disc], undefined);
    assert.ok(loaded.originals["lg-mr23gn-us"]);
    console.log("Webmin handset menu, per-pair repair, stale edit, zoom and button choices survived reboot.");
    process.exit(0);
} catch (error) {
    console.error(error, room?.board.serial.slice(-1300));
    process.exit(1);
}

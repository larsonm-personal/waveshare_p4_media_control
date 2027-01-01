// A pointer-down lives in the browser. Its one complete release must still
// refer to the exact control revision and artwork seen at pointer-down.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { television } from "./tv.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const endpoints = { "192.0.2.20:3001": tv.target, "192.0.2.10:8080": denon.target };
const room = await openRoom(folder, image, {
    drive: new Map(),
    route: (host, port) => endpoints[host + ":" + port],
});
const second = room.browser();
const hold = ({ dial }) => ({
    handset: "tv",
    revision: dial.handsets.revision,
    version: dial.version,
    x: 240,
    y: 518,
});
const quiet = async () => {
    await room.advance(250);
    assert.deepEqual(tv.log.keys, []);
    assert.deepEqual(denon.state.writes, []);
};

try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    await room.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await room.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    await room.advance(1400);
    await second("login", { password });
    assert.equal((await second("state")).pairing, false);
    await second("remote-settings", {}, 403);
    await room.api("input", { page: "home", version: (await room.api("dial")).dial.version });
    const start = await room.api("dial");
    const held = hold(start);
    // The second browser takes control without changing the page or a binding.
    const receipt = await second("input", { page: "home", version: held.version });
    assert.equal(receipt.dial.page, "home");
    assert.notEqual(receipt.inputVersion, held.version);
    await room.api("input", held, 409);
    await quiet();

    // Only a visibility filter changes. An old coordinate stays stale even
    // when paired with the newest room version and the same TV role.
    const before = hold(await second("dial"));
    const menu = await room.api("remote-settings", {});
    const selected = structuredClone(menu.selected);
    selected.remotes.tv.hide_tags = ["broadcast_tv"];
    await room.api("remote-settings", { previous: menu.selected, selected });
    const current = await room.api("dial");
    assert.notEqual(before.revision, current.dial.handsets.revision);
    await second("input", before, 409);
    await second("input", { ...before, version: current.dial.version }, 409);
    await second(
        "remote-position",
        { role: "tv", revision: before.revision, view: { x: 0.5, y: 0.5, scale: 1 } },
        409,
    );
    await room.api("remote-settings", { previous: selected, selected: menu.selected });
    await quiet();

    const original = await room.api("buttons");
    const draft = structuredClone(original.pages);
    const apply = (revision, pages) => ({ action: "apply", revision, draft: JSON.stringify(pages) });
    draft.home.right = { device: "denon", action: "compression", value: "off", label: "Movie" };
    await room.api("buttons", apply(original.revision, draft));
    const old = await second("buttons");
    const press = { version: (await second("dial")).dial.version, gesture: "touch 415 233 415 233" };
    draft.home.right.value = "medium";
    await room.api("buttons", apply(old.revision, draft));
    const changed = await room.api("buttons");
    assert.deepEqual(changed.pages.home.right, draft.home.right);
    assert.equal(changed.pages.home.right.label, old.pages.home.right.label);
    await second("buttons", apply(old.revision, old.pages), 409);
    await second("input", press, 409);
    await quiet();
    await room.api("buttons", apply(changed.revision, original.pages));

    // Sign-out revokes a held release. A new, current press still works once.
    const abandoned = hold(await second("dial"));
    await second("logout", {});
    await second("input", abandoned, 401);
    await quiet();
    const fresh = hold(await room.api("dial"));
    await room.api("input", fresh);
    await room.until(() => tv.log.keys.length, "fresh Up", 3000);
    await room.api("input", fresh, 409);
    await room.advance(300);
    assert.deepEqual(tv.log.keys, ["type:button\nname:UP\n\n"]);
    assert.deepEqual(denon.state.writes, []);
    console.log(
        "Two browsers, same-page takeover, changed filter, same label and logout suppressed all stale effects. One fresh LG Up.",
    );
    process.exit(0);
} catch (error) {
    console.error(error, room.board.serial.slice(-480));
    process.exit(1);
}

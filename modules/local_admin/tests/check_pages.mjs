// A restore edits the chosen part of a draft and leaves the original available for Cancel.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const read = (file) => readFileSync(new URL(file, import.meta.url), "utf8");
const page = (name) => JSON.parse(read("../../../src/defaults/pages/" + name + ".json"));
const { actionId, arrangeTiles, pageResets, swapAssignment, timeoutFields } = runInNewContext(
    read("../web/pages_editor.js") +
        "\n({actionId, arrangeTiles, pageResets, swapAssignment, timeoutFields})",
    {
        document: {
            createElement: () => ({
                append(_title, input) {
                    this.input = input;
                },
                setCustomValidity(message) {
                    this.error = message;
                },
            }),
        },
    },
);
const heart = { action: "handset.press", role: "tv", button: "heart" };
assert.equal(actionId(heart), "handset.press:tv:heart");
assert.notEqual(actionId(heart), actionId({ ...heart, button: "home" }));
assert.notEqual(actionId(heart), actionId({ ...heart, role: "shield" }));
assert.notEqual(actionId(heart), actionId({ action: "handset.open", role: "tv" }));

const defaults = {
    home: page("home"),
    handsets: page("handsets"),
    handset: page("handset"),
    network: page("network"),
    favorites: page("favorites"),
    settings: page("settings"),
    shortcuts: page("shortcuts"),
    menus: [page("menu_pairing"), page("menu_shortcuts")],
};
const resets = pageResets(defaults, (key) => key);
const draft = structuredClone(defaults);
draft.home.center = "pause";
draft.favorites.captions.title = "Movie controls";
draft.settings.list.exit.center = [-48, 148];
draft.network.regions.back.center = [48, 148];
draft.shortcuts.push({ mods: ["ctrl"], key: "1", bind: "play/pause" });
draft.menus.reverse();
draft.menus[0].row = "none";
draft.menus[1].back = "menu.close";

const inputs = [];
const timers = timeoutFields({ append: (label) => inputs.push(label.input) }, defaults.settings);
timers.fill(draft.settings);
const [screen, sleep] = inputs;
assert.equal(screen.value, defaults.settings.screen_seconds.join(", "));
for (const bad of ["", "60,", "10,5", "90,90", "10.5", "3601"]) {
    screen.value = bad;
    screen.oninput();
    assert.ok(screen.error);
}
screen.value = "30,90, 120";
screen.oninput();
assert.equal(screen.error, "");
sleep.value = "1, 5, 10";
timers.write(draft.settings);
draft.settings = structuredClone(draft.settings);
assert.deepEqual(draft.settings.screen_seconds, [30, 90, 120]);
assert.deepEqual(draft.settings.sleep_minutes, [1, 5, 10]);
timers.fill(draft.settings);
assert.equal(screen.value, "30, 90, 120");
const before = structuredClone(draft);
assert.deepEqual({ ...resets.get("favorites")(draft) }, { ...before, favorites: defaults.favorites });

assert.deepEqual({ ...resets.get("settings")(draft) }, { ...before, settings: defaults.settings });
assert.deepEqual({ ...resets.get("network")(draft) }, { ...before, network: defaults.network });
assert.deepEqual({ ...resets.get("home")(draft) }, { ...before, home: defaults.home });
assert.deepEqual({ ...resets.get("shortcuts")(draft) }, { ...before, shortcuts: [] });
assert.deepEqual(
    { ...resets.get("shortcuts menu")(draft) },
    {
        ...before,
        menus: [defaults.menus[1], before.menus[1]],
    },
);
assert.deepEqual(draft, before);

// A fixed ID and a position can occupy the same scene. Only the tile group swaps.
const labels = [{ id: "disc" }, { id: "shield" }];
function tile(value) {
    return { group: "tiles", select: { value }, previous: value };
}
const left = tile("select scene 1");
const right = tile("select scene 2");
const hidden = tile("none");
const other = { ...tile("select scene 2"), group: "links" };
const bindings = [other, left, right, hidden];
function choose(item, value) {
    item.select.value = value;
    swapAssignment(item, bindings, labels);
    assert.equal(item.previous, value);
}
choose(left, "scene.select:shield");
assert.equal(right.select.value, "select scene 1");
assert.equal(other.select.value, "select scene 2");
choose(right, "select scene 2");
assert.equal(left.select.value, "select scene 1");
choose(left, "scene.select:disc"); // Switch to fixed in place.
choose(right, "select scene 1");
assert.equal(left.select.value, "select scene 2");
choose(right, "none");
choose(left, "select scene 4");
assert.equal(hidden.select.value, "none");

// A split edits the two assigned angles only. Reset keeps custom radii and navigation bars.
const angles = page("scenes").regions;
const custom = structuredClone(angles);
custom.bottom_left.radius = [80, 222];
custom.top.size = [152, 50];
const saved = structuredClone(custom);
const split = structuredClone(arrangeTiles(custom, angles, ["bottom_left", "top_right"]));
assert.deepEqual(split, {
    ...saved,
    bottom_left: { ...saved.bottom_left, angle: [180, 0] },
    top_right: { ...saved.top_right, angle: [0, 180] },
});
assert.deepEqual(custom, saved);
assert.deepEqual(structuredClone(arrangeTiles(split, angles, null)), saved);
assert.deepEqual(angles, page("scenes").regions);

// Role IDs stay distinct in the select values. Moving a handset leaves scene links alone.
const remotes = page("handsets");
const lg = actionId(remotes.top_right);
const shield = actionId(remotes.bottom_right);
assert.notEqual(lg, shield);
const upper = { ...tile(lg), group: "handsets" };
const lower = { ...tile(shield), group: "handsets" };
bindings.push(upper, lower);
choose(upper, shield);
assert.equal(lower.select.value, lg);
assert.equal(left.select.value, "select scene 4");
const edited = { ...draft, handsets: { ...remotes, top_right: "none" } };
assert.deepEqual({ ...resets.get("handsets")(edited) }, draft);

const viewer = page("handset");
const first = { ...tile(actionId(viewer.left)), group: "viewer" };
const second = { ...tile(actionId(viewer.right)), group: "viewer" };
bindings.push(first, second);
choose(first, second.select.value);
assert.equal(first.select.value, "handset.zoom");
assert.equal(second.select.value, "page.back");
const swapped = { ...edited, handset: { ...viewer, left: viewer.right, right: viewer.left } };
assert.deepEqual({ ...resets.get("handset")(swapped) }, edited);

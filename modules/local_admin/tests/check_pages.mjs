// A restore edits the chosen part of a draft and leaves the original available for Cancel.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const read = (file) => readFileSync(new URL(file, import.meta.url), "utf8");
const page = (name) => JSON.parse(read("../../../src/defaults/pages/" + name + ".json"));
const { arrangeTiles, pageResets, swapAssignment } = runInNewContext(
    read("../web/pages_editor.js") + "\n({arrangeTiles, pageResets, swapAssignment})",
);
const defaults = {
    home: page("home"),
    shortcuts: page("shortcuts"),
    menus: [page("menu_pairing"), page("menu_shortcuts")],
};
const resets = pageResets(defaults, (key) => key);
const draft = structuredClone(defaults);
draft.home.center = "pause";
draft.shortcuts.push({ mods: ["ctrl"], key: "1", bind: "play/pause" });
draft.menus.reverse();
draft.menus[0].row = "none";
draft.menus[1].back = "menu.close";
const before = structuredClone(draft);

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

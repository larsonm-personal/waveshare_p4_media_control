// A draft edit never touches the comparison copy sent back on Save layouts.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const source = new URL("../../../desktop/remotes/button_edits.js", import.meta.url);
const { buttonEdits, keypadEdits } = runInNewContext(
    readFileSync(source, "ascii") + "\n({buttonEdits, keypadEdits})",
    { structuredClone },
);
const saved = {
    profile: "panasonic-n2qayb001206",
    revision: 1,
    mode: "ip_first",
    ir: {
        destination: "infrared.den",
        device: "disc",
        commands: { play: "Play", tv_input: "Input" },
    },
    overrides: {
        tv_input: { action: { action: "remote.ir" } },
        status: { unavailable: "No status key in this room." },
    },
};
const before = structuredClone(saved);
const draft = structuredClone(saved);
const edits = buttonEdits(draft, saved);
const shortcut = { action: { action: "receiver.input", value: "BD" } };
assert.equal(edits.previous("play"), null);
draft.ir.commands.pause = "Pause";
edits.assign("tv_input", shortcut);
assert.equal(draft.ir.commands.tv_input, undefined);
assert.equal(edits.previous("tv_input").command, "Input");
edits.assign("status");
edits.undo("tv_input");
assert.deepEqual(draft.overrides.tv_input, saved.overrides.tv_input);
assert.equal(edits.previous("tv_input"), null);
assert.equal(draft.overrides.status, undefined);
assert.equal(draft.ir.commands.pause, "Pause");
edits.undo("status");
edits.undo("pause");
assert.deepEqual(draft, before);

// Only the action changed. Its saved IR name belongs to one device on one emitter.
edits.assign("play", shortcut);
assert.equal(draft.ir.commands.play, undefined);
for (const field of ["destination", "device"]) {
    draft.ir[field] = "alternate";
    assert.equal(edits.previous("play").requiredRoute[field], saved.ir[field]);
    edits.undo("play");
    assert.equal(draft.ir[field], "alternate");
    assert.equal(draft.ir.commands.play, undefined);
    assert.equal(draft.overrides.play, shortcut);
    draft.ir[field] = saved.ir[field];
}
edits.undo("play");
assert.deepEqual(draft, before);
assert.deepEqual(saved, before);

// A different layout starts at its original assignments even if it repeats a button ID.
for (const other of [undefined, { ...saved, revision: 2 }, { ...saved, profile: "other" }]) {
    const fresh = { profile: saved.profile, revision: saved.revision };
    const keys = buttonEdits(fresh, other);
    assert.equal(keys.previous("tv_input"), null);
    keys.assign("tv_input", shortcut);
    keys.undo("tv_input");
    assert.ok(!Object.hasOwn(fresh, "overrides"));
    assert.ok(!Object.hasOwn(fresh, "ir"));
}

// A Roku key may have the same name on two different devices. Never copy it
// when changing emitters, switching devices or undoing an edit.
const original = { destination: "infrared.den", device: "roku", commands: { up: "Up" } };
const route = structuredClone(original);
const keypad = keypadEdits(route, original);
route.commands.down = "Down";
assert.equal(keypad.switchDevice(), false);
for (const field of ["destination", "device"]) {
    route[field] = "other";
    assert.ok(keypad.switchDevice());
    assert.equal(Object.keys(route.commands).length, 0);
    route.commands.up = "Up";
    assert.ok(keypad.changed("up"));
    keypad.undo("up");
    assert.equal(route.commands.up, undefined);
    route[field] = original[field];
    assert.ok(keypad.switchDevice());
    assert.equal(route.commands.down, "Down");
    assert.equal(keypad.changed("up"), false);
}
delete route.commands.up;
keypad.undo("up");
assert.equal(route.commands.up, "Up");
assert.equal(original.commands.down, undefined);
keypad.undo("down");
assert.deepEqual(route, original);

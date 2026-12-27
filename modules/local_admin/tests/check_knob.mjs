// Exercise the browser's rotary input independently of the P4 transport.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const source = (name) => readFileSync(new URL("../web/" + name, import.meta.url), "utf8");
function element() {
    return {
        children: [],
        attrs: {},
        classList: { add() {}, toggle() {}, remove() {} },
        append(child) {
            this.children.push(child);
        },
        replaceChildren() {
            this.children = [];
        },
        querySelector() {
            return this.children.find((c) => c.attrs["aria-pressed"] === "true");
        },
        click() {
            this.onclick();
        },
        setAttribute(name, value) {
            this.attrs[name] = value;
        },
    };
}
const preview = runInNewContext(source("dial_knob.js") + source("dial_svg.js") + "\ndialPreview", {
    document: { createDocumentFragment: element, createElementNS: element, createElement: element },
});
let rotation;
const rim = {
    classList: { add() {}, remove() {} },
    style: {
        setProperty(name, value) {
            assert.equal(name, "--rotation");
            rotation = value;
        },
        removeProperty() {
            rotation = undefined;
        },
    },
    setPointerCapture() {},
};
const svg = {
    ...element(),
    setPointerCapture() {},
    getBoundingClientRect: () => ({ left: 10, top: 20, width: 233, height: 233 }),
    replaceChildren(frame) {
        this.frame = frame;
    },
};
const dial = {
    querySelector: (key) => (key === ".dialRim" ? rim : svg),
    getBoundingClientRect: () => ({ left: -10, top: 0, width: 273, height: 273 }),
    addEventListener(name, listener) {
        this[name] = listener;
    },
};
const nodes = { ".dialKnob": dial, svg, p: {}, output: {}, ".pageTabs": element() };
const sent = [];
let now = 0;
const view = preview(
    { querySelector: (key) => nodes[key] },
    (tag, command) => sent.push([tag, command]),
    () => now,
);
const polar = (degrees) => ({
    button: 0,
    pointerId: 1,
    isPrimary: true,
    clientX: 126.5 + 125 * Math.cos((degrees * Math.PI) / 180),
    clientY: 136.5 + 125 * Math.sin((degrees * Math.PI) / 180),
});
function spin(direction) {
    rim.onpointerdown(polar(170));
    for (let n = 1; n <= 120; n++) rim.onpointermove(polar(170 + direction * n * 6));
    rim.onpointerup(polar(170 + direction * 720));
}
let tag = 1;
view.live([], String(tag));
for (const direction of [1, -1]) {
    spin(direction);
    let total = 0;
    while (sent.length) {
        const [version, command] = sent.shift();
        assert.equal(version, String(tag));
        const steps = Number(command.split(" ")[1]);
        assert.ok(direction * steps > 0 && Math.abs(steps) <= 6);
        total += steps;
        const next = String(++tag);
        // The frame and POST response can arrive in either order.
        if (tag % 2) view.live([], next);
        view.inputResult(204, next);
        if (!(tag % 2)) view.live([], next);
    }
    assert.equal(total, 120 * direction);
}
function wheel(target = svg, deltaY = 100, ctrlKey = false, x = target === rim ? 252 : 126.5) {
    let captured = false;
    dial.wheel({
        target,
        clientX: x,
        clientY: 136.5,
        stopPropagation() {},
        deltaY,
        ctrlKey,
        preventDefault() {
            captured = true;
        },
    });
    return captured;
}
wheel();
wheel();
assert.deepEqual(sent.splice(0), [[String(tag), "turn -1"]]);
view.inputResult(204, String(++tag));
view.live([], String(++tag)); // Local input overtook the acknowledged turn.
assert.equal(sent.length, 0);
wheel();
wheel();
// A fresh frame can show a handheld adjustment. The host withholds the
// input version even though the request itself succeeded.
view.live([], String(++tag));
view.inputResult(204);
assert.equal(sent.length, 1);
sent.length = 0;
wheel();
wheel();
view.inputResult(0); // Lost reply. No retries or leftover steps.
assert.equal(sent.length, 1);
sent.length = 0;
wheel();
wheel();
now += 1300; // A stalled connection must not drain old turns.
view.inputResult(204, String(++tag));
view.live([], String(tag));
assert.equal(sent.length, 1);
view.live([], undefined);
wheel();
assert.equal(sent.length, 1);
console.log("Multi-turn rotation, wheel batching, interruption and view-only mode passed.");

// One phone gesture should move the SVG immediately and commit only on release.
const settings = [
    ["thumb", 411, 131, 5, 136, 68, 0],
    ["list", 67, 113, 332, 240, 0, 120],
];
const finger = (y) => ({ pointerId: 2, button: 0, isPrimary: true, clientX: 127, clientY: 20 + y / 2 });
sent.length = 0;
// A scrollable screen uses swipes. Only the rim can move the angle here.
view.live(settings, "list");
assert.equal(wheel(svg, -100, true), false); // Browser zoom.
assert.equal(wheel(svg, 100, false, 300), false); // Beyond the visible rim.
const rowsAtStart = svg.frame.children[2].children[0];
// The browser can keep delivering events to the rim after the pointer moves inside.
assert.equal(wheel(rim, 100, false, 126.5), true);
assert.equal(rowsAtStart.attrs.transform, "translate(0,-20)");
wheel();
wheel();
assert.equal(rowsAtStart.attrs.transform, "translate(0,-60)");
assert.equal(svg.frame.children[0].attrs.transform, "translate(0,34)");
assert.equal(rotation, undefined);
assert.deepEqual(sent.splice(0), [["list", "touch 233 243 233 223"]]);
view.inputResult(204, "lower");
const at = (position) => [settings[0], [...settings[1].slice(0, 5), position, 120]];
view.live(at(20), "lower");
assert.equal(svg.frame.children[2].children[0].attrs.transform, "translate(0,-40)");
assert.deepEqual(sent.splice(0), [["lower", "touch 233 253 233 213"]]);
wheel(); // Crossing onto the rim drops the queued menu motion.
wheel(svg, -100, false, 252); // The pointer is on the ring, even with an old SVG target.
view.live(at(60), "edge");
view.inputResult(204, "edge");
assert.deepEqual(sent.splice(0), [["edge", "turn 1"]]);
assert.equal(rotation, "6deg");
view.inputResult(204, "edge");
wheel(svg, -100);
assert.deepEqual(sent.splice(0), [["edge", "touch 233 223 233 243"]]);
assert.equal(rotation, "6deg");
view.inputResult(409);

// A request in flight cannot snap the list back under the pointer.
view.live(at(80), "approach");
wheel();
wheel();
wheel(); // Already clamped to the bottom.
wheel(svg, -100);
wheel(svg, -100);
wheel(svg, -100);
assert.equal(svg.frame.children[2].children[0].attrs.transform, "translate(0,20)");
assert.deepEqual(sent.splice(0), [["approach", "touch 233 243 233 223"]]);
view.live(at(100), "partial");
assert.equal(svg.frame.children[2].children[0].attrs.transform, "translate(0,40)");
view.inputResult(204, "partial");
assert.deepEqual(sent.splice(0), [["partial", "touch 233 213 233 253"]]);
view.inputResult(409);
assert.equal(svg.frame.children[2].children[0].attrs.transform, "translate(0,0)");

// Scrolling into a boundary must neither turn the knob nor tap the last row.
view.live(at(0), "top");
wheel(svg, -100);
assert.equal(sent.length, 0);
view.live(at(117), "near-edge");
wheel();
assert.deepEqual(sent.splice(0), [["near-edge", "touch 233 238 233 227"]]);
view.live(at(120), "bottom");
view.inputResult(204, "bottom");
wheel();
assert.equal(rotation, "6deg");
assert.equal(sent.length, 0);

// Row browsers have a thumb but no smooth list. A list with no travel fits.
view.live([settings[0]], "browser");
wheel();
assert.deepEqual(sent.splice(0), [["browser", "touch 233 253 233 213"]]);
assert.equal(rotation, "6deg");
view.inputResult(204, "browser");
view.live([["list", 67, 113, 332, 240, 0, 0]], "fits");
wheel();
assert.deepEqual(sent.splice(0), [["fits", "turn -1"]]);
assert.equal(rotation, "0deg");
view.inputResult(204, "fits");
console.log("Center wheel scrolls lists only. Rim and non-scrolling pages still turn.");

view.live(settings, "a");
const [thumb, , clip] = svg.frame.children;
const rows = clip.children[0];
svg.onpointerdown(finger(300));
svg.onpointermove(finger(270));
assert.equal(rows.attrs.transform, "translate(0,-30)");
assert.equal(thumb.attrs.transform, "translate(0,17)");
assert.equal(sent.length, 0);
svg.onpointermove(finger(-25));
assert.equal(rows.attrs.transform, "translate(0,-120)");
svg.onpointerup(finger(-25));
assert.deepEqual(sent.splice(0), [["a", "touch 234 300 234 0"]]);
view.inputResult(409);
assert.equal(rows.attrs.transform, "translate(0,0)");
for (const stop of ["onpointercancel", "onlostpointercapture", "onpointerup"]) {
    svg.onpointerdown(finger(300));
    svg.onpointermove(finger(250));
    svg[stop](finger(300)); // Even a drag back to its origin is never a tap.
    assert.equal(rows.attrs.transform, "translate(0,0)");
}
svg.onpointerdown(finger(300));
svg.onpointermove(finger(215));
view.live([], "b");
svg.onpointerup(finger(215));
assert.equal(sent.length, 0);
console.log("Pixel drag, off-dial release, cancellation and page changes passed.");

// Mouse and touch can both be primary. The ring owns the gesture even
// between turn acknowledgements, when the transport is no longer busy.
view.live(settings, "c");
rim.onpointerdown(polar(0));
wheel(); // An active drag owns both surfaces.
wheel(rim);
rim.onpointermove(polar(6));
assert.deepEqual(sent.splice(0), [["c", "turn 1"]]);
view.inputResult(204, "d");
view.live(settings, "d");
const heldRows = svg.frame.children[2].children[0];
svg.onpointerdown(finger(300));
svg.onpointermove(finger(240));
assert.equal(heldRows.attrs.transform, undefined);
rim.onpointerup(polar(6));
svg.onpointerup(finger(240));
assert.equal(sent.length, 0);

// Grabbing the ring during an unfinished swipe also drops its preview
// and release. A fresh swipe works as soon as capture ends.
for (const stop of ["onpointerup", "onpointercancel", "onlostpointercapture"]) {
    svg.onpointerdown(finger(300));
    svg.onpointermove(finger(270));
    assert.equal(heldRows.attrs.transform, "translate(0,-30)");
    rim.onpointerdown(polar(6));
    assert.equal(heldRows.attrs.transform, "translate(0,0)");
    rim[stop](polar(6));
    svg.onpointerup(finger(260));
    assert.equal(sent.length, 0);
}
svg.onpointerdown(finger(300));
svg.onpointerup(finger(270));
assert.deepEqual(sent.splice(0), [["d", "touch 234 300 234 270"]]);
view.inputResult(409);
console.log("Ring capture excludes menu swipes until release or cancellation.");

// A read-only preview scrolls locally. It cannot send button presses to the room.
view.close();
view.open({ Settings: [settings, settings, settings] }, false, "Settings");
rim.onpointerdown(polar(0));
svg.onpointerdown(finger(300));
svg.onpointermove(finger(240));
svg.onpointerup(finger(240));
assert.equal(nodes.output.textContent, "Swipe or turn the rim | 0%");
rim.onpointerup(polar(0));
svg.onpointerdown(finger(300));
svg.onpointermove(finger(282));
svg.onpointerup(finger(282));
assert.equal(nodes.output.textContent, "Swipe or turn the rim | 15%");
const beforeScroll = rotation;
wheel();
assert.equal(nodes.output.textContent, "Swipe or turn the rim | 32%");
assert.equal(rotation, beforeScroll);
wheel(rim);
assert.equal(nodes.output.textContent, "Swipe or turn the rim | 48%");
assert.notEqual(rotation, beforeScroll);
assert.equal(sent.length, 0);
console.log("Saved preview retains a partial scroll without sending input.");

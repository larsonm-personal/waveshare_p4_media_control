// Exercise the browser's rotary input independently of the P4 transport.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { element } from "./dial_dom.mjs";

const source = (name) => readFileSync(new URL("../web/" + name, import.meta.url), "utf8");
const timers = new Map();
function expire(ms) {
    const callback = timers.get(ms);
    timers.delete(ms);
    callback();
}
const preview = runInNewContext(source("dial_knob.js") + source("dial_svg.js") + "\ndialPreview", {
    clearTimeout(id) {
        timers.delete(id);
    },
    setTimeout(callback, ms) {
        timers.set(ms, callback);
        return ms;
    },
    document: { createElementNS: element, createElement: element },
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
let boundsReads = 0;
const svg = {
    ...element(),
    setPointerCapture() {},
    getBoundingClientRect() {
        boundsReads++;
        return { left: 10, top: 20, width: 233, height: 233 };
    },
};
let knobReads = 0;
const dial = {
    querySelector: (key) => (key === ".dialRim" ? rim : svg),
    getBoundingClientRect() {
        knobReads++;
        return { left: -10, top: 0, width: 273, height: 273 };
    },
    addEventListener(name, listener) {
        this[name] = listener;
    },
};
const nodes = { ".dialKnob": dial, svg, p: element(), output: {}, ".pageTabs": element() };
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
    knobReads = 0;
    spin(direction);
    assert.equal(knobReads, 1);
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
const finger = (y) => ({
    target: svg,
    pointerId: 2,
    button: 0,
    isPrimary: true,
    clientX: 127,
    clientY: 20 + y / 2,
});
sent.length = 0;
// The reply is visible under the dial, even if the normal status line is below the fold.
view.live([], "player");
const guide = nodes.p.textContent;
svg.onpointerdown(finger(139));
svg.onpointerup(finger(139));
view.inputResult(204, "player", "IR sent");
view.live([], "player-updated", true);
assert.equal(nodes.p.textContent, "IR sent");
expire(2400);
assert.equal(nodes.p.textContent, guide);
svg.onpointerdown(finger(139));
svg.onpointerup(finger(139));
view.inputResult(204, "player", "IR uncertain");
assert.equal(nodes.p.textContent, "IR uncertain");
view.live([], "another-page");
assert.equal(nodes.p.textContent, guide);
view.notice("Setting level...", false, 8000);
view.live([], "busy", true);
assert.equal(nodes.p.textContent, "Setting level...");
view.live([], undefined);
expire(8000);
assert.equal(nodes.p.textContent, "Live | View only");
assert.equal(sent.splice(0).length, 2);

// A scrollable screen uses swipes. Only the rim can move the angle here.
view.live(settings, "list");
assert.equal(wheel(svg, -100, true), false); // Browser zoom.
assert.equal(wheel(svg, 100, false, 300), false); // Beyond the visible rim.
const rowsAtStart = svg.children[2].children[0];
// The browser can keep delivering events to the rim after the pointer moves inside.
assert.equal(wheel(rim, 100, false, 126.5), true);
assert.equal(rowsAtStart.attrs.transform, "translate(0,-20)");
wheel();
wheel();
assert.equal(rowsAtStart.attrs.transform, "translate(0,-60)");
assert.equal(svg.children[0].attrs.transform, "translate(0,34)");
assert.equal(rotation, undefined);
assert.deepEqual(sent.splice(0), [["list", "touch 233 243 233 223"]]);
view.inputResult(204, "lower");
const at = (position) => [settings[0], [...settings[1].slice(0, 5), position, 120]];
view.live(at(20), "lower");
assert.equal(svg.children[2].children[0].attrs.transform, "translate(0,-40)");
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
assert.equal(svg.children[2].children[0].attrs.transform, "translate(0,20)");
assert.deepEqual(sent.splice(0), [["approach", "touch 233 243 233 223"]]);
view.live(at(100), "partial");
assert.equal(svg.children[2].children[0].attrs.transform, "translate(0,40)");
view.inputResult(204, "partial");
assert.deepEqual(sent.splice(0), [["partial", "touch 233 213 233 253"]]);
view.inputResult(409);
assert.equal(svg.children[2].children[0].attrs.transform, "translate(0,0)");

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
const [thumb, , clip] = svg.children;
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

// Two swipes can overlap the first reply. Keep the second preview under
// the finger while that frame arrives, then send only the remaining distance.
view.live(settings, "first-swipe");
boundsReads = 0;
const savedRows = svg.children[2].children[0];
svg.onpointerdown(finger(300));
svg.onpointermove(finger(280));
svg.onpointerup(finger(250));
assert.deepEqual(sent.splice(0), [["first-swipe", "touch 234 300 234 250"]]);
svg.onpointerdown(finger(300));
svg.onpointermove(finger(270));
assert.equal(savedRows.attrs.transform, "translate(0,-80)");
view.live(at(50), "second-swipe");
view.inputResult(204, "second-swipe");
assert.equal(savedRows, svg.children[2].children[0]);
assert.equal(savedRows.attrs.transform, "translate(0,-30)");
svg.onpointermove(finger(255));
svg.onpointerup(finger(255));
assert.equal(boundsReads, 2);
assert.deepEqual(sent.splice(0), [["second-swipe", "touch 233 255 233 210"]]);
// A tap while the list is still ahead cannot select an old row.
svg.onpointerdown(finger(250));
svg.onpointerup(finger(250));
view.inputResult(204, "settled");
view.live(at(95), "settled");
assert.equal(savedRows.attrs.transform, "translate(0,0)");
assert.equal(sent.length, 0);

// The visible list target is absolute and bound to the acknowledged frame.
// A delayed GET must not silently roll it back like expired wheel detents.
view.live(settings, "slow-a");
svg.onpointerdown(finger(300));
svg.onpointerup(finger(250));
svg.onpointerdown(finger(280));
svg.onpointerup(finger(240));
assert.deepEqual(sent.splice(0), [["slow-a", "touch 234 300 234 250"]]);
now += 2500;
view.live(at(50), "slow-b");
view.inputResult(204, "slow-b");
assert.deepEqual(sent.splice(0), [["slow-b", "touch 233 253 233 213"]]);
view.inputResult(204, "slow-c");
view.live(at(90), "slow-c");
assert.equal(sent.length, 0);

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
const heldRows = svg.children[2].children[0];
svg.onpointerdown(finger(300));
svg.onpointermove(finger(240));
assert.equal(heldRows.attrs.transform, "translate(0,0)");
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

// The round remote has a movable picture, an independent thumb and a fixed header.
const remote = (x, y, role = "tv") => [
    [
        "handset",
        x,
        y,
        700,
        1400,
        role,
        [
            [30, 30],
            [50, 30],
            [50, 50],
        ],
        0,
        [-270, 36, -1167, 233, 48],
    ],
    ["thumb", 444, 161, 6, 40, 112, 0],
    ["box", 0, 0, 466, 108, 0, 0, -1],
];
const atXY = (x, y) => ({ ...finger(y), clientX: 10 + x / 2 });
const picture = () => svg.children[0].attrs.transform;
view.live(remote(0, 108), "tv");
svg.onpointerdown(atXY(260, 310));
svg.onpointermove(atXY(180, 210));
assert.equal(picture(), "translate(-80,-100)");
assert.equal(svg.children[1].attrs.transform, "translate(0,8)");
assert.equal(svg.children.at(-1).attrs.transform, undefined);
assert.equal(sent.length, 0);
svg.onpointerup(atXY(180, 210));
assert.deepEqual(sent.splice(0), [["tv", "touch 260 310 180 210"]]);

// The first frame arrives in the middle of the next swipe. No snap back.
svg.onpointerdown(atXY(200, 320));
svg.onpointermove(atXY(140, 240));
assert.equal(picture(), "translate(-140,-180)");
view.live(remote(-80, 8), "tv2");
assert.equal(picture(), "translate(-60,-80)");
view.inputResult(204, "tv2");
assert.equal(picture(), "translate(-60,-80)");
svg.onpointerup(atXY(140, 240));
assert.deepEqual(sent.splice(0), [["tv2", "touch 263 273 203 193"]]);
view.inputResult(204, "tv3");
view.live(remote(-140, -72), "tv3");

// Crossing a knob control while panning, returning to the start or losing
// capture must never become a real press.
for (const stop of ["onpointercancel", "onlostpointercapture", "onpointerup"]) {
    svg.onpointerdown(atXY(329, 77));
    svg.onpointermove(atXY(26, 290));
    assert.equal(picture(), "translate(-130,213)");
    svg[stop](atXY(329, 77));
    assert.equal(picture(), "translate(0,0)");
}
assert.equal(sent.length, 0);
const angleBefore = rotation;
wheel();
wheel();
wheel();
wheel(svg, -100);
assert.equal(picture(), "translate(0,-80)");
assert.equal(rotation, angleBefore);
assert.deepEqual(sent.splice(0), [["tv3", "touch 233 253 233 213"]]);
// Taps while the picture is ahead of the puck are discarded, not queued.
svg.onpointerdown(finger(225));
svg.onpointerup(finger(225));
view.inputResult(204, "tv4");
view.live(remote(-140, -112), "tv4");
assert.equal(picture(), "translate(0,-40)");
assert.deepEqual(sent.splice(0), [["tv4", "touch 233 253 233 213"]]);
view.inputResult(409);
assert.equal(picture(), "translate(0,0)");
wheel(rim, -100);
assert.equal(picture(), "translate(0,-48)");
assert.deepEqual(sent.splice(0), [["tv4", "turn 1"]]);
view.inputResult(0);
assert.equal(picture(), "translate(0,0)");

view.live(remote(0, -1164), "near-bottom");
wheel();
assert.equal(picture(), "translate(0,-3)");
// The browser can move the thumb a fraction of a pixel.
assert.equal(svg.children[1].attrs.transform, "translate(0,0.24)");
assert.deepEqual(sent.splice(0), [["near-bottom", "touch 233 238 233 227"]]);
view.live(remote(0, -1167), "bottom");
view.inputResult(204, "bottom");
wheel();
assert.equal(sent.length, 0);
wheel(svg, -100);
wheel(svg, -100);
view.inputResult(204, "late");
view.live(remote(0, 108, "receiver"), "different-device");
assert.deepEqual(sent.splice(0), [["bottom", "touch 233 213 233 253"]]);
svg.onpointerdown(atXY(137, 77));
svg.onpointerup(atXY(137, 77));
assert.deepEqual(sent.splice(0), [["different-device", "touch 137 77 137 77"]]);
view.inputResult(409);
// Large bursts use bounded swipes. Stopping short of the end must leave
// the thumb at the destination while the intermediate frames arrive.
view.live(remote(0, 108), "burst");
for (let i = 0; i < 13; i++) wheel();
assert.deepEqual(sent.splice(0), [["burst", "touch 233 253 233 213"]]);
view.inputResult(204, "burst1");
view.live(remote(0, 68), "burst1");
assert.equal(picture(), "translate(0,-480)");
assert.deepEqual(sent.splice(0), [["burst1", "touch 233 433 233 33"]]);
view.live(remote(0, -332), "burst2");
view.inputResult(204, "burst2");
assert.equal(picture(), "translate(0,-80)");
assert.deepEqual(sent.splice(0), [["burst2", "touch 233 273 233 193"]]);
view.inputResult(204, "burst3");
view.live(remote(0, -412), "burst3");
assert.equal(picture(), "translate(0,0)");
assert.equal(sent.length, 0);
console.log("Handset drag, wheel, rim, capture loss, delayed frames and target changes passed.");

// Native SVG hits light immediately, independent of the firmware reply.
// The image, key regions and header survive scroll acknowledgements.
const art = view.handset.art;
view.live(remote(0, -200), "unpaired");
assert.equal(view.handset.art, art);
const key = (px) => {
    const classes = new Set();
    const target = {
        classList: { add: (name) => classes.add(name), remove: (name) => classes.delete(name) },
        closest: (name) => (name === "polygon.key" ? target : null),
    };
    return { ...atXY(px, 200), target, lit: () => classes.has("pressed") };
};
const first = key(200),
    second = key(330);
svg.onpointerdown(first);
assert.ok(first.lit());
assert.equal(sent.length, 0);
svg.onpointerup(first);
assert.ok(first.lit());
svg.onpointerdown(second);
svg.onpointerup(second);
assert.ok(!first.lit() && second.lit());
assert.deepEqual(sent.splice(0), [["unpaired", "touch 200 200 200 200"]]);
expire(200);
assert.ok(!second.lit());
view.inputResult(204, "unpaired", "API unavailable");
assert.equal(nodes.p.textContent, "API unavailable");
svg.onpointerdown(first);
svg.onpointermove(atXY(200, 170));
assert.ok(!first.lit());
svg.onpointerup(first);
svg.onpointerdown(first);
svg.onlostpointercapture(first);
assert.ok(!first.lit());
assert.equal(sent.length, 0);
svg.onpointerdown(first);
svg.onpointerup(first);
view.inputResult(409);
assert.ok(first.lit());
expire(200);
assert.ok(!first.lit());
sent.length = 0;
console.log("First contact, busy presses, unpaired keys and cancellation passed.");

// A swipe previews during a key request. Only a matching reply can
// release that movement, even if the key returned an unchanged frame.
for (const status of [204, 409]) {
    view.live(remote(0, 0), "pending-key");
    svg.onpointerdown(first);
    svg.onpointerup(first);
    svg.onpointerdown(first);
    svg.onpointermove(atXY(200, 150));
    svg.onpointerup(atXY(200, 150));
    assert.equal(picture(), "translate(0,-50)");
    assert.deepEqual(sent.splice(0), [["pending-key", "touch 200 200 200 200"]]);
    view.inputResult(status, "pending-key", "API unavailable");
    if (status === 204) {
        assert.deepEqual(sent.splice(0), [["pending-key", "touch 233 258 233 208"]]);
        view.inputResult(409);
    }
    assert.equal(picture(), "translate(0,0)");
    assert.equal(sent.length, 0);
}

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

// A new clock label keeps the physical target. A replacement cancels it.
view.live([["text", 233, 233, 100, "1:00", 16, 0, 0, 0]], "held");
sent.length = 0;
svg.onpointerdown(finger(233));
view.live([["text", 233, 233, 100, "1:01", 16, 0, 0, 0]], "held");
svg.onpointerup(finger(233));
assert.deepEqual(sent.splice(0), [["held", "touch 234 233 234 233"]]);
view.inputResult(204, "held");
svg.onpointerdown(finger(233));
view.live([], "replacement");
svg.onpointerup(finger(233));
assert.equal(sent.length, 0);
view.close();
console.log("Clock repaint held the press and replacement canceled it.");

// Post receipts can race a public read, another browser and an old lease.
// Only the matching contact owns the result. Never turn an update into a POST.
let writes = 0,
    lastMessage,
    reply;
const inputTests = runInNewContext(
    source("../room/live.js") + "\n({sendInput, followReceipt, suspendDial})",
    {
        current: { dial: { version: "1", serial: 1, page: "home" } },
        el: () => ({ open: false }),
        dialUpdates: { receipt() {} },
        api: async (path) => {
            assert.equal(path, "input");
            ++writes;
            return reply;
        },
        report: (id, text) => {
            assert.equal(id, "tvFeedback");
            lastMessage = text;
        },
        setTimeout(callback, ms) {
            timers.set(ms, callback);
            return ms;
        },
        clearTimeout(id) {
            timers.delete(id);
        },
    },
);
const button = { remote: "tv", key: "up" };
const sample = (serial, id, state = "pending", text = "Sending key...") => ({
    serial,
    page: "home",
    feedback: { id, state, text },
});
reply = { dial: sample(2, 11), receipt: 11 };
await inputTests.sendInput(button);
assert.equal(lastMessage, "Sending key...");
inputTests.followReceipt(sample(1, 10, "sent", "Another key"));
assert.equal(lastMessage, "Sending key...");
inputTests.followReceipt(sample(3, 11, "sent", "Key sent"));
assert.match(lastMessage, /^Key sent/);
inputTests.followReceipt(sample(4, 11, "confirmed", "Late result"));
assert.doesNotMatch(lastMessage, /Late result/);
reply = { dial: sample(5, 12), receipt: 12 };
await inputTests.sendInput(button);
inputTests.followReceipt(sample(6, 13, "sent", "Other browser"));
assert.match(lastMessage, /Uncertain/);
reply = { dial: sample(7, 14), receipt: 14 };
await inputTests.sendInput(button);
expire(8000);
assert.match(lastMessage, /Check the device/);
inputTests.followReceipt(sample(8, 14));
assert.match(lastMessage, /Still waiting/);
inputTests.followReceipt(sample(9, 14, "confirmed", "State confirmed"));
assert.equal(lastMessage, "State confirmed");
inputTests.suspendDial();
inputTests.followReceipt(sample(10, 14, "sent", "Stale session"));
assert.equal(lastMessage, "");
reply = { dial: sample(11, 15, "blocked", "Set volume limit"), receipt: 15 };
await inputTests.sendInput(button);
assert.match(lastMessage, /under Denon receiver/);
inputTests.suspendDial();
assert.equal(writes, 4);
console.log("Only the current contact received its key result. Silent replies caused no replay.");

// A stationary named button can outlive the player. Earlier contacts must
// expire even when the same button exists after the switch.
{
    const client = { dial: { version: "old" } };
    const posts = [];
    const browser = runInNewContext(source("../room/live.js") + "\n({bindControl,playTime})", {
        current: client,
        el: () => ({ open: false }),
        api: async (name, form) => {
            posts.push([name, form]);
            return { dial: { serial: 1 }, message: "Accepted" };
        },
        report() {},
        dialUpdates: { receipt() {} },
    });
    const button = {};
    browser.bindControl(button, { playback: "next" });
    button.onpointerdown();
    client.dial.version = "new";
    button.onclick({ detail: 1 });
    button.onpointerdown();
    button.onpointercancel();
    button.onclick({ detail: 1 });
    assert.equal(posts.length, 0);
    button.onpointerdown();
    button.onclick({ detail: 1 });
    assert.equal(posts.length, 1);
    assert.equal(posts[0][1].playback, "next");
    assert.equal(posts[0][1].version, "new");
    assert.equal(browser.playTime(62), "1:02");
    assert.equal(browser.playTime(3782), "1:03:02");
}

// Replay contacts over the live Webmin viewport without a browser or any devices.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const source = new URL("../../../desktop/remotes/viewport.js", import.meta.url);
const listeners = {};
const key = {};
let underPointer = key;
let resize;
const create = runInNewContext(readFileSync(source, "utf8") + "\nremoteViewport", {
    window: {
        addEventListener(name, fn) {
            listeners[name] = fn;
        },
    },
    document: { elementFromPoint: () => underPointer },
    ResizeObserver: class {
        constructor(callback) {
            resize = callback;
        }
        observe() {}
    },
    DOMPoint: class {
        constructor(x, y) {
            this.x = x;
            this.y = y;
        }
        matrixTransform(inverse) {
            return inverse(this);
        }
    },
});
const face = {
    style: {},
    setAttribute(name, value) {
        this[name] = value;
    },
    getScreenCTM: () => ({
        inverse:
            () =>
            ({ x, y }) => [x - 10, y - 20],
    }),
};
const scroll = {
    setPointerCapture() {},
    getBoundingClientRect: () => ({ left: 10, top: 20 }),
    clientWidth: 300,
    clientHeight: 400,
    get scrollWidth() {
        return parseFloat(face.style.width);
    },
    get scrollHeight() {
        return parseFloat(face.style.height);
    },
};
const zoom = { setAttribute() {} };
const thumb = { style: {} };
const taps = [];
const changes = [];
let pressed;
const view = create(scroll, face, thumb, zoom, {
    changed(view) {
        changes.push(view);
    },
    press(region) {
        pressed = region;
    },
    cancel() {
        pressed = null;
    },
    release(point) {
        taps.push(point);
    },
});
view.restore(undefined, { width: 300, height: 1200, left: 0, top: 0, right: 300, bottom: 1200 });
let timeStamp = 500;
function pointer(type, id, x, y, target = key, pointerType = "mouse") {
    if (type === "down") listeners.pointerdown();
    scroll["onpointer" + type]({
        pointerId: id,
        pointerType,
        timeStamp,
        button: 0,
        isPrimary: id === 1,
        clientX: x,
        clientY: y,
        preventDefault() {},
        target: { closest: () => target },
    });
}
const down = () => pointer("down", 1, 110, 220);
const up = () => pointer("up", 1, 110, 220);
down();
assert.equal(pressed, key);
up();
assert.deepEqual(taps, [[100, 200]]);
for (const cancel of [
    () => pointer("move", 1, 110, 196),
    () => pointer("cancel", 1, 110, 220),
    () => scroll.onlostpointercapture({ pointerId: 1 }),
    () => scroll.onwheel(),
    () => listeners.blur(),
    () => listeners.pointerdown(), // second contact in the header
    view.reset,
]) {
    down();
    cancel();
    pointer("move", 1, 110, 220);
    up();
    assert.equal(pressed, null);
}
down();
underPointer = null;
up();
underPointer = key;
assert.equal(taps.length, 1);

// One finger leaves scrolling to the browser. Neither its pointer cancellation
// nor a touch during momentum may release a key.
const touch = (type, y) => pointer(type, 1, 110, y, key, "touch");
touch("down", 220);
touch("move", 180);
assert.equal(scroll.scrollTop, 0);
touch("cancel", 180);
touch("down", 220);
scroll.scrollTop = 90;
scroll.onscroll({ timeStamp });
touch("up", 220);
timeStamp += 16;
touch("down", 220);
touch("up", 220);
timeStamp += 200;
assert.equal(pressed, null);
assert.equal(taps.length, 1);

// Pinch from a key onto blank space. The midpoint moves as the fingers
// spread. After the second finger lifts, only panning can resume.
view.restore();
touch("down", 220);
assert.equal(pressed, key);
pointer("down", 2, 210, 220, null, "touch");
assert.equal(pressed, null);
pointer("move", 2, 260, 220);
assert.equal(face.style.width, "450px");
assert.equal(scroll.scrollLeft, 50);
assert.equal(scroll.scrollTop, 100);
pointer("up", 2, 260, 220);
pointer("move", 1, 90, 180);
assert.equal(scroll.scrollLeft, 70);
assert.equal(scroll.scrollTop, 140);
up();
assert.equal(taps.length, 1);
const saved = view.save();
zoom.onclick();
assert.equal(face.style.width, "600px");
zoom.onclick();
assert.equal(face.style.width, "300px");
view.restore(saved);
assert.equal(face.style.width, "450px");
assert.equal(scroll.scrollTop, 140);
assert.equal(scroll.scrollLeft, 70);
down();
up();
assert.equal(taps.length, 2);

// A different screen can put the same point under its center. Restoring
// and delayed browser scroll events must never echo a new position.
assert.equal(saved.scale, 1.5);
assert.equal(saved.x, 220 / 450);
assert.equal(saved.y, 340 / 1800);
const before = changes.length;
scroll.clientWidth = 450;
scroll.clientHeight = 600;
down();
view.restore(saved);
scroll.onscroll({ timeStamp });
up();
assert.equal(pressed, null);
assert.equal(taps.length, 2);
assert.equal(scroll.scrollLeft, 105);
assert.equal(scroll.scrollTop, 210);
assert.equal(changes.length, before);
scroll.scrollTop = 750;
scroll.onscroll({ timeStamp });
assert.equal(changes.at(-1).y, 1050 / 2700);
assert.equal(changes.length, before + 1);

// Cropping the blank grip and shoulders changes the scroll range, never
// the artwork coordinates saved to the puck.
scroll.clientWidth = 300;
scroll.clientHeight = 400;
view.restore(undefined, { width: 300, height: 1200, left: 30, top: 100, right: 270, bottom: 900 });
assert.equal(face.viewBox, "0 100 300 800");
assert.equal(view.save().y, 0.25);
assert.equal(thumb.hidden, false);
view.restore({ scale: 2, x: 0.5, y: 0.5 });
assert.equal(face.viewBox, "30 100 240 800");
assert.equal(scroll.scrollLeft, 90);
assert.equal(scroll.scrollTop, 800);
assert.equal(view.save().y, 0.5);
assert.equal(view.save().x, 0.5);
scroll.clientHeight = 600;
resize();
assert.equal(scroll.scrollTop, 700);
assert.equal(view.save().y, 0.5);
scroll.onscroll({ timeStamp });
assert.equal(changes.length, before + 1);
view.restore(undefined, { width: 300, height: 1200, left: 40, top: 100, right: 260, bottom: 500 });
assert.equal(thumb.hidden, true);
assert.equal(view.save().y, 0.25);

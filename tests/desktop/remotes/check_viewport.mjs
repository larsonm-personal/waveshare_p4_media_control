// Replay contacts over the live Webmin viewport without a browser or any devices.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const source = new URL("../../../desktop/remotes/viewport.js", import.meta.url);
const listeners = {};
const key = {};
let underPointer = key;
const create = runInNewContext(readFileSync(source, "utf8") + "\nremoteViewport", {
    window: {
        addEventListener(name, fn) {
            listeners[name] = fn;
        },
    },
    document: { elementFromPoint: () => underPointer },
    ResizeObserver: class {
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
const scroll = {
    setPointerCapture() {},
    getBoundingClientRect: () => ({ left: 10, top: 20 }),
    clientWidth: 300,
    clientHeight: 400,
    scrollHeight: 1200,
};
const face = {
    style: {},
    getScreenCTM: () => ({
        inverse:
            () =>
            ({ x, y }) => [x - 10, y - 20],
    }),
};
const zoom = { setAttribute() {} };
const thumb = { style: {} };
const taps = [];
let pressed;
const view = create(scroll, face, thumb, zoom, {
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
view.restore();
function pointer(type, id, x, y, target = key) {
    if (type === "down") listeners.pointerdown();
    scroll["onpointer" + type]({
        pointerId: id,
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

// Pinch from a key onto blank space. The midpoint moves as the fingers
// spread. After the second finger lifts, only panning can resume.
view.restore();
down();
pointer("down", 2, 210, 220, null);
assert.equal(pressed, null);
pointer("move", 2, 260, 220);
assert.equal(face.style.width, "150%");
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
assert.equal(face.style.width, "200%");
zoom.onclick();
assert.equal(face.style.width, "100%");
view.restore(saved);
assert.equal(face.style.width, "150%");
assert.equal(scroll.scrollTop, 140);
assert.equal(scroll.scrollLeft, 70);
down();
up();
assert.equal(taps.length, 2);

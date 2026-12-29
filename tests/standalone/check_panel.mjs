// Port 18442 uses the framebuffer panel. Webmin's SVG wheel tests never run this handler.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const room = await openRoom(folder, image);
const { board } = room;
const rim = { style: {} };
const screen = {
    width: 466,
    height: 466,
    getBoundingClientRect: () => ({ left: 34, top: 34, width: 466, height: 466 }),
    getContext: () => ({ createImageData() {} }),
};
const dial = {
    contains: (hit) => hit === rim || hit === screen,
    setPointerCapture() {},
};
const info = { open: false };
const background = { closest: () => null };
const log = { closest: (selector) => selector.includes("#events") };
const document = {
    scrollingElement: { clientHeight: 800, scrollHeight: 800 },
    getElementById: (id) => ({ dial, screen, rim, info })[id],
    elementFromPoint: (x) => {
        if (x < 500) return screen;
        if (x < 534) return rim;
        return x < 700 ? background : log;
    },
    addEventListener(name, listener) {
        this[name] = listener;
    },
};
const script = readFileSync(new URL("../../desktop/firmware/shared/screen.js", import.meta.url), "utf8");
const bind = runInNewContext(script + "\nbindDial", {
    document,
    clearTimeout,
    setTimeout,
});
let reports = 0;
bind({
    panelWheel: true,
    pointer(kind, x, y) {
        ++reports;
        board.pointer(kind === "down" ? { x, y } : null);
    },
    rotate(steps) {
        board.turn(steps);
    },
});
const frame = async () => (await room.api("state")).dial;

async function wheel(x, deltaY, turns, captured = true) {
    const angle = rim.style.transform,
        before = board.pulses;
    let prevented = false;
    reports = 0;
    // The wheel event can still target the rim when the pointer has moved.
    document.wheel({
        target: rim,
        clientX: x,
        clientY: 267,
        deltaY,
        preventDefault() {
            prevented = true;
        },
    });
    assert.equal(prevented, captured);
    await room.advance(450);
    assert.equal(board.pulses - before, turns);
    assert.equal(angle !== rim.style.transform, Boolean(turns));
    if (!captured || turns) assert.equal(reports, 0);
    return frame();
}
async function tap(x, y) {
    board.pointer({ x, y });
    board.pointer(null);
    await room.advance(500);
}
try {
    await room.until(() => board.serial.includes("Webmin ready"), "ready");
    await room.api("login", { password });
    const settings = await room.api("input", { page: "settings", version: (await frame()).version });
    assert.equal(settings.dial.row, 0);
    assert.equal((await wheel(267, -100, 0)).row, 0); // Top stop never falls through.
    const moved = await wheel(267, 100, 0);
    assert.ok(moved.row > 0 && moved.row < 1);
    await room.api("input", { page: "home", version: moved.version });
    await wheel(267, 100, 0);
    assert.equal(reports, 3); // A swipe even when the firmware ignores it.
    await wheel(610, 100, 1);
    await wheel(750, 100, 0, false); // Output log.
    document.scrollingElement.scrollHeight = 1200;
    await wheel(610, 100, 0, false); // Short window with normal page scrolling.
    document.scrollingElement.scrollHeight = 800;
    info.open = true;
    await wheel(267, 100, 0, false);
    info.open = false;

    // A local hold gets a cue without publishing a new action or drawing
    // those pixels on the browser. Crossing the drag threshold permanently
    // cancels the cue, even if the finger returns to the same shortcut.
    const home = await frame();
    const initialPixels = Buffer.from(board.pixels);
    board.pointer({ x: 307, y: 75 });
    await room.advance(180);
    const pressed = await frame();
    assert.equal(pressed.page, "home");
    assert.deepEqual(pressed.commands, home.commands);
    assert.ok(!initialPixels.equals(board.pixels), "no local press feedback");
    board.pointer({ x: 307, y: 98 });
    await room.advance(180);
    assert.ok(initialPixels.equals(board.pixels), "drag left the shortcut highlighted");
    board.pointer({ x: 307, y: 75 });
    await room.advance(180);
    assert.ok(initialPixels.equals(board.pixels), "reversal revived the hold");
    board.pointer(null);
    await room.advance(500);
    assert.equal((await frame()).page, "home");
    assert.ok(initialPixels.equals(board.pixels), "release left a mark on Home");
    // A quick swipe can also start and end on the same shortcut.
    board.pointer({ x: 307, y: 63 });
    board.pointer({ x: 307, y: 87 });
    board.pointer(null);
    await room.advance(500);
    assert.equal((await frame()).page, "home");
    await tap(307, 75);
    await tap(340, 133);
    const initial = await frame();
    assert.equal(initial.panel_role, "tv");
    const top = (view) => view.commands.find((command) => command[0] === "handset")[2];
    const scrolled = await wheel(267, 100, 0);
    assert.equal(top(scrolled), top(initial) - 40);
    assert.equal(top(await wheel(267, -100, 0)), top(initial));
    await wheel(514, -100, 1);
    const drag = { pointerId: 1, button: 0, clientX: 514, clientY: 267 };
    dial.onpointerdown(drag);
    const held = await wheel(267, 100, 0);
    dial.onpointerup(drag);
    assert.equal(top(held), top(initial) - 48);
    console.log("Panel swipes stayed on the face. Only the rim and unused space pulsed the encoder.");
    process.exit(0);
} catch (error) {
    console.error(error);
    process.exit(1);
}

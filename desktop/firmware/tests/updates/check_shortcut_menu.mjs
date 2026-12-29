// The same editor receives local touch, authenticated Webmin gestures and HID reports.
// Each expected SVG update must coincide with a changed panel framebuffer.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    scrollToEnd,
    command,
    see,
    frames,
    expectFrame,
    inputVersion,
    send,
    share,
} from "./live_board.mjs";

const report = runInNewContext(
    readFileSync(new URL("../../monitor/keyboard.js", import.meta.url), "utf8") + "\nkeyboardReport",
);
const keys = (...down) => command(report("array", down));
const row = (index, label, local = false) => {
    const y = index === 4 ? 411 : 143 + index * 60;
    expectFrame(() => (local ? tap(233, y) : send("touch 233 " + y + " 233 " + y)), label);
};
function listen() {
    row(0, /Choose keys/);
    row(0, /Listening/);
}
function bind(level) {
    listen();
    expectFrame(() => keys(224, 30), /Pick device/);
    keys();
    row(0, /Denon/);
    row(level, level === 2 ? /Review/ : /Already used/);
}
try {
    // A first shortcut promotes the saved display preferences into the full wheel.
    see(/OTA state menu/);
    wait(180);
    tap(233, 380);
    tap(233, 411);
    tap(233, 411);
    tap(233, 143); // Factory screen timeout goes from 60 to 120 seconds.
    scrollToEnd();
    tap(233, 263);
    see(/Display settings saved/);
    restart();
    share(true);
    command("kbd array");
    see(/KBD ready/);
    keys();
    wait(240);
    row(4, /Blu-ray/, true);
    row(4, /Screen off/);
    expectFrame(() => send("touch 233 330 233 74"), /Shortcuts/);
    row(3, /Add shortcut/, true);
    listen();
    const listening = inputVersion();
    expectFrame(() => wait(10100), /Timed out/);
    send("touch 233 143 233 143", 409, listening); // A queued tap cannot restart learning.
    row(4, /Add shortcut/);
    bind(2);
    row(2, /Add shortcut/, true);
    const firstSave = board.serial.match(/^OTA shortcut stack (\d+) saved=1/m);
    assert.ok(firstSave && Number(firstSave[1]) > 0, "Expected a successful first shortcut stack sample");
    console.log("First shortcut minimum remaining task stack (bytes)", firstSave[1]);
    bind(3);
    assert.match(frames().at(-1)[1], /Compression Medium/);
    assert.match(frames().at(-1)[1], /Compression High/);
    row(2, /Add shortcut/); // Keep existing
    bind(3);
    row(3, /Review/);
    row(1, /Add shortcut/); // Cancel after choosing Replace
    assert.match(frames().at(-1)[1], /Compression Medium/);
    row(4, /Screen off/);
    row(4, /Blu-ray/);
    expectFrame(() => tap(233, 55), /Shield/);

    const prior = frames().length;
    keys(224);
    wait(240);
    assert.ok(
        !frames()
            .slice(prior)
            .some((m) => m[1].includes("Hold Ctrl")),
    );
    expectFrame(() => wait(380), /Hold Ctrl/);
    assert.match(frames().at(-1)[1], /Ctrl \+ 1/);
    board.turn(-3);
    wait(450);
    expectFrame(() => keys(), /Shield/);
    assert.doesNotMatch(board.serial, /Sent |Denon compression |Denon volume /);

    // A quick chord runs directly, with no intervening guide.
    const start = frames().length;
    command(report("array", [224]) + "\n" + report("array", [224, 30]));
    see(/Denon compression Medium confirmed/);
    keys();
    wait(450);
    assert.ok(
        !frames()
            .slice(start)
            .some((m) => m[1].includes("Hold Ctrl")),
    );
    assert.equal(board.serial.match(/Sent Denon compression Medium/g)?.length, 1);
    board.powerCycle();
    see(/OTA state menu/);
    wait(250);
    board.serial = "";
    tap(233, 307);
    const read = (pattern) => {
        see(pattern);
        const file = JSON.parse(board.serial.match(pattern)[1]);
        return JSON.parse(file.replace(/^\/\/.*$/gm, ""));
    };
    assert.equal(read(/^OTA doc display\.jsonc rw (.+)$/m).dark_after_seconds, 120);
    const saved = read(/^OTA doc pages\/shortcuts\.jsonc rw (.+)$/m);
    assert.deepEqual(saved, [
        { mods: ["ctrl"], key: "1", bind: { device: "denon", action: "compression", value: "medium" } },
    ]);
    console.log(
        "Shortcut learning, conflicts, Ctrl guide, panel/SVG, saved timer and shortcut persistence passed.",
    );
} finally {
    chip.free();
}

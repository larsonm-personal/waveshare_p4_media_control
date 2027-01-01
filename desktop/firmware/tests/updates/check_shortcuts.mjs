// Exercise a real HID report decoder, settings storage and button dispatch on one P4.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { sendFile } from "../../emulator/ota_host.mjs";
import { apply, board, chip, command, nvs, open, post, read, see, tap, wait } from "./ha_board.mjs";

const report = runInNewContext(
    readFileSync(new URL("../../monitor/keyboard.js", import.meta.url), "utf8") + "\nkeyboardReport",
);
const usage = runInNewContext(
    readFileSync(new URL("../../shared/keyboard_usage.js", import.meta.url), "utf8") + "\nkeyboardUsage",
);
const chord = [224, usage("Digit1")];
function send(line) {
    chip.uart_input(new TextEncoder().encode(line + "\n"));
    wait(260);
}
function menu() {
    see(/OTA state menu/);
    wait(200);
}
function inputProfile(step) {
    command("hid-profile " + step);
    see(new RegExp("OTA input profile " + step + " passed"));
    const storage = nvs();
    for (const address of [
        "87,87,87,87,87,87",
        "88,88,88,88,88,88",
        "93,93,93,93,93,93",
        "94,94,94,94,94,94",
    ]) {
        assert.ok(!storage.includes(address) && !board.serial.includes(address));
    }
    if (step === "bind" || step === "replace") {
        assert.ok(storage.includes('"hid_input":"sealed:v1:'));
        assert.ok(storage.includes('"hid_output":"sealed:v1:'));
    }
}
function room(layout, step) {
    menu();
    inputProfile(step);
    tap(233, 380);
    see(/OTA state room/);
    command("kbd " + layout);
    see(/KBD ready/);
    return (...keys) => send(report(layout, keys));
}
function press(key) {
    key(...chord);
    key();
}

try {
    open();
    const { pages } = read("pages");
    assert.deepEqual(pages.shortcuts, []);
    const medium = { device: "denon", action: "compression", value: "medium" };
    pages.home.right = medium;
    pages.home.left = { ...medium, value: "off" };
    pages.shortcuts.push({ mods: ["ctrl"], key: "1", bind: medium });
    post(pages, 202, "bind");
    const review = Buffer.from(board.pixels);
    apply();
    assert.deepEqual(read("pages").pages, pages);
    const duplicate = { mods: ["Ctrl"], key: "1", bind: "play/pause" };
    post({ ...pages, shortcuts: [...pages.shortcuts, duplicate] }, 422, "bind");
    assert.deepEqual(read("pages").pages, pages);
    tap(233, 354);
    // Merely saving public shortcuts cannot enroll a keyboard.
    const key = room("array", "bind");
    key();
    // One burst, as emitted by the panel when Ctrl is clicked before 1.
    send(report("array", [224]) + "\n" + report("array", chord));
    see(/Denon compression Medium confirmed/);
    key(...chord);
    send("kbd drop");
    send("kbd array");
    key(...chord);
    key();
    assert.equal(board.serial.match(/Sent Denon compression Medium/g)?.length, 1);
    assert.doesNotMatch(board.serial, /already set/);
    tap(411, 233);
    see(/Denon compression Medium already set/);
    tap(55, 233);
    see(/Denon compression Off confirmed/);
    command("n");
    see(/Disconnected/);
    press(key);
    see(/Shortcut unavailable/);
    send("n");
    see(/Reconnected/);
    wait(1500);
    assert.doesNotMatch(board.serial, /Sent Denon compression/);

    // Read the exact Webmin bindings from USB, move the button and reboot.
    board.powerCycle();
    menu();
    inputProfile("replace");
    board.serial = "";
    tap(233, 307);
    see(/OTA state armed 2 USB drive/);
    const home = JSON.parse(see(/^OTA doc pages\/home\.jsonc rw (.+)$/m)[1]);
    const shortcuts = JSON.parse(see(/^OTA doc pages\/shortcuts\.jsonc rw (.+)$/m)[1]);
    const changed = structuredClone(pages);
    changed.home = JSON.parse(home.replace(/^\/\/.*$/gm, ""));
    changed.shortcuts = JSON.parse(shortcuts.replace(/^\/\/.*$/gm, ""));
    assert.deepEqual(changed, pages);
    changed.home.top = changed.home.right;
    changed.home.right = "next";
    const edits = { "pages/home.jsonc": "// Moved button\n" + JSON.stringify(changed.home) };
    sendFile(chip, Buffer.from(JSON.stringify(edits)), "normal", "docs");
    see(/OTA state copied/);
    command("eject");
    see(/OTA state wheelReview/);
    // The UART announces the state before LVGL draws it. Wait for the
    // same pages-only review seen over Webmin before tapping Apply.
    for (let i = 0; i < 50 && !review.equals(board.pixels); ++i) wait(20);
    assert.ok(review.equals(board.pixels), "USB review did not reach the screen");
    apply();
    assert.deepEqual(read("pages").pages, changed);
    tap(233, 354);
    const second = room("bitmap", "forget");
    second();
    press(second);
    see(/Denon compression Medium confirmed/);
    tap(233, 55);
    see(/Denon compression Medium already set/);
    assert.equal(board.serial.match(/Sent Denon compression Medium/g)?.length, 1);
    board.powerCycle();
    menu();
    inputProfile("empty");
    console.log(
        "Reboot and USB edits kept both sealed roles. Input loss released Phone and Shield. Forget survived reboot.",
    );
    console.log("P4 shortcuts passed across Webmin, USB, reboot, held keys, report layouts and reconnect.");
} finally {
    chip.free();
}

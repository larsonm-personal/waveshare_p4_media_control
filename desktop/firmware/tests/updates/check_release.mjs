// Run the signed board profile with the stock touch, knob and ROM models.
// The fixture supplies broken slot headers or a pending boot selection.
import assert from "node:assert/strict";
import { dirname } from "node:path";
import { readFileSync } from "node:fs";
import { serialPlan } from "../../emulator/serial_plan.mjs";
import { breakBoot, restoreSerial } from "../../emulator/recovery.mjs";
import { openBoard } from "../test_board.mjs";

const [emulator, image, mode, version, build] = process.argv.slice(2);
const { chip, board, wait, tap, restart, scrollToEnd } = await openBoard([emulator, image]);

function boot(slot, pending) {
    for (let i = 0; i < 100 && !board.ready; ++i) wait(50);
    assert.ok(board.ready, board.serial.slice(-600));
    wait(150);
    const report = "OTA boot " + version + " " + build + " ota_" + slot + " pending=" + Number(pending);
    assert.ok(board.serial.includes(report), board.serial.slice(-900));
    assert.doesNotMatch(board.serial, /Simulated room|^ROOM |OTA state menu|abort\(\)|Guru Meditation/m);
}

function settings() {
    tap(233, 411);
    return Buffer.from(board.pixels);
}

try {
    if (mode === "serial") {
        boot(0, false);
        const defaults = settings();
        tap(233, 143); // Change screen timeout.
        const changed = Buffer.from(board.pixels);
        assert.ok(!changed.equals(defaults));
        scrollToEnd();
        tap(233, 263); // Save display.
        restart();
        boot(0, false);
        assert.ok(settings().equals(changed), "Saved display setting did not survive restart");

        const merged = readFileSync(image);
        const plan = serialPlan(dirname(image), merged);
        // After exhausting its slots the bootloader itself requests a reset.
        board.allowRestart = true;
        breakBoot(board);
        board.allowRestart = false;
        assert.match(board.serial, /slot 0 is not bootable/);
        assert.match(board.serial, /slot 1 is not bootable/);
        restoreSerial(board, merged, plan);
        boot(0, false);
        assert.ok(settings().equals(changed), "Serial recovery overwrote saved display settings");
        console.log("Recovered from two unbootable slots using the separate ZIP files.");
        scrollToEnd();
        tap(233, 323);
        board.allowRestart = true;
        board.serial = "";
        tap(233, 263); // Restore defaults must restart the board itself.
        board.allowRestart = false;
        assert.match(board.serial, /OTA reset/);
        boot(0, false);
        assert.ok(settings().equals(defaults), "Defaults did not survive restart");
    } else {
        boot(1, true);
        assert.doesNotMatch(board.serial, /OTA confirmed/);
        if (mode === "confirm") {
            wait(3500);
            assert.match(board.serial, /OTA confirmed ota_1/);
        }
        restart();
        boot(mode === "confirm" ? 1 : 0, false);
    }
    console.log("Board release passed", mode, version, build);
} finally {
    chip.free();
}

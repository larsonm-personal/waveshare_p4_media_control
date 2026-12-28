// Interrupt signed updates at the board boundary. Leave boot selection
// and recovery decisions to the firmware.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { openBoard } from "../test_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";
import { UpdateFault } from "../../emulator/update_fault.mjs";
import { flashLayout, breakBoot, restoreSerial } from "../../emulator/recovery.mjs";
import { serialPlan } from "../../emulator/serial_plan.mjs";

const [emulator, image] = process.argv.slice(2);
const { chip, board, wait, tap } = await openBoard([emulator, image]);
board.allowRestart = true;
const candidate = readFileSync(resolve(dirname(image), "trial-1.1.0.bin"));
const fault = new UpdateFault();
const command = (text) => chip.uart_input(new TextEncoder().encode(text + "\n"));

function see(pattern, expectAbort = false) {
    for (let i = 0; i < 5000; ++i) {
        if (pattern.test(board.serial)) return;
        if (!expectAbort && /OTA error|Guru Meditation|abort\(\)/.test(board.serial)) break;
        wait(16);
    }
    throw Error("Expected " + pattern + "\n" + board.serial.slice(-700));
}
function menu(version, slot, reset) {
    see(/OTA state menu/);
    wait(180);
    assert.ok(board.serial.includes("(" + reset + ")"), board.serial.slice(0, 240));
    assert.ok(board.serial.includes("OTA boot " + version + " "));
    assert.ok(board.serial.includes("ota_" + slot + " pending=0"));
}
function start(path) {
    board.serial = "";
    tap(233, { lan: 183, usb: 245, drive: 307 }[path]);
    if (path === "lan") {
        see(/OTA state login/);
        command("login pc");
    }
    see(/OTA state armed/);
    board.serial = "";
    sendFile(chip, candidate);
}
function inject(mode) {
    fault.arm(mode);
    let log = "";
    for (let i = 0; i < 5000; ++i) {
        // Consume UART in batches like the browser worker, including any
        // progress markers already printed during the tap on Verify.
        if (fault.apply(board)) return log + board.serial;
        log += board.serial;
        if (/OTA (error|confirmed|state menu)/.test(board.serial)) break;
        board.serial = "";
        wait(16);
    }
    throw Error("Missed " + mode + " interrupt\n" + log.slice(-800));
}
function approve() {
    see(/OTA state review/);
    wait(180);
    board.serial = "";
    tap(233, 401);
}

try {
    menu("1.0.0", 0, "POWERON");
    board.restart();
    menu("1.0.0", 0, "SW_SYS_RESET");
    board.turn(2);
    board.pointer({ x: 233, y: 183 });
    board.powerCycle();
    menu("1.0.0", 0, "POWERON");
    assert.equal(board.pulses, 0);
    assert.doesNotMatch(board.serial, /OTA LAN opened/);
    console.log("ROM distinguished power-on and software reset. Queued input cleared.");

    const initial = chip.flash_state();
    for (const path of ["lan", "usb", "drive"]) {
        start(path);
        if (path === "drive") {
            see(/OTA state copied/);
            command("eject");
            approve();
        }
        const log = inject("midwrite");
        assert.match(log, /OTA power cut during write at 50%/);
        assert.doesNotMatch(log, /OTA state reboot|OTA confirmed/);
        menu("1.0.0", 0, "POWERON");
        const flash = chip.flash_state();
        const selected = Buffer.from(initial.subarray(0x1d000, flashLayout.second));
        assert.ok(
            selected.equals(flash.subarray(0x1d000, flashLayout.second)),
            "Boot selection or active app changed",
        );
        assert.ok(
            candidate
                .subarray(8192, 16384)
                .equals(flash.subarray(flashLayout.second + 8192, flashLayout.second + 16384)),
        );
        assert.ok(
            flash
                .subarray(flashLayout.second + candidate.length - 4096, flashLayout.second + candidate.length)
                .every((b) => b === 255),
        );
        console.log(path, "partial write left the original app selected.");
    }

    start("usb");
    approve();
    assert.match(inject("cut"), /OTA boot 1\.1\.0 \w+ ota_1 pending=1/);
    menu("1.0.0", 0, "POWERON");
    assert.doesNotMatch(board.serial, /OTA confirmed/);
    console.log("Power loss before confirmation rolled back.");

    start("usb");
    approve();
    const reset = inject("touch");
    assert.match(reset, /OTA state reboot/);
    assert.equal(board.touch.connected, false);
    see(/OTA state menu/, true);
    assert.match(board.serial, /app_init: App version:\s+1\.1\.0/);
    assert.match(board.serial, /No LCD touch found on I2C bus/);
    assert.match(board.serial, /abort\(\) was called/);
    assert.doesNotMatch(board.serial, /OTA confirmed/);
    assert.match(board.serial, /CST9217: Resolution X: 466, Y: 466/);
    assert.match(board.serial, /OTA boot 1\.0\.0 \w+ ota_0 pending=0/);
    assert.ok(board.touch.connected);
    console.log("Missing touch at startup caused rollback. Touch returned on the previous app.");
    wait(180);

    start("usb");
    approve();
    see(/OTA confirmed ota_1/);
    see(/OTA state menu/);
    assert.equal(breakBoot(board, "ota_1"), true);
    menu("1.0.0", 0, "POWERON");
    assert.match(board.serial, /slot 1 is not bootable/);
    assert.equal(breakBoot(board), false);
    assert.match(board.serial, /No bootable app partitions/);
    const original = readFileSync(image);
    restoreSerial(board, original, serialPlan(dirname(image), original, "trial-1.0.0.bin"));
    menu("1.0.0", 0, "POWERON");
    console.log("Bootloader fallback, double failure and serial repair passed.");
} finally {
    chip.free();
}

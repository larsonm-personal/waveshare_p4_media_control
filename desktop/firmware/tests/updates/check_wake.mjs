// Exercise the signed image through the physical input paths. Black pixels
// test panel blanking only. The simulation never asks the CPU to sleep.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { openBoard } from "../test_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap } = await openBoard(process.argv.slice(2));
board.allowRestart = true;
const lit = () => board.pixels.some((byte) => byte);
function see(pattern) {
    for (let i = 0; i < 1200; ++i) {
        if (pattern.test(board.serial)) return;
        if (/OTA error|Guru Meditation|abort\(\)|stack overflow/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-1100));
}
function dark() {
    wait(2400);
    assert.ok(!lit(), "Expected black RGB565 scanout after the 2 s timeout");
}
function menu() {
    see(/OTA state menu/);
    wait(180);
    board.serial = "";
}

try {
    menu();
    tap(233, 307);
    see(/OTA state armed 2/);
    const file = JSON.parse(board.serial.match(/^OTA doc display\.jsonc rw (.+)$/m)[1]);
    const settings = file.replace('"dark_after_seconds": 60', '"dark_after_seconds": 2');
    assert.notEqual(settings, file);
    sendFile(chip, Buffer.from(JSON.stringify({ "display.jsonc": settings })), "normal", "docs");
    see(/OTA state copied/);
    chip.uart_input(Buffer.from("eject\n"));
    see(/OTA state wheelReview/);
    wait(180);
    tap(313, 347);
    menu();

    // Stay on USB beyond the dial timeout and inject PWR during transfer.
    tap(233, 245);
    see(/OTA state armed 1/);
    wait(2500);
    assert.ok(lit());
    const image = readFileSync(resolve(dirname(process.argv[3]), "trial-1.1.0.bin"));
    sendFile(chip, image);
    see(/OTA state receiving/);
    board.powerKey();
    see(/OTA state review/);
    wait(2500);
    assert.ok(lit());
    assert.doesNotMatch(board.serial, /PWR |OTA state installing|OTA confirmed/);
    tap(310, 342); // Cancel the offer.
    menu();
    tap(233, 380);
    see(/OTA state room/);
    assert.ok(lit());
    assert.doesNotMatch(board.serial, /PWR /);
    console.log("USB remained visible. PWR could neither approve the update nor leak into the dial.");

    tap(233, 233); // Pause, so we can compare entire frames after waking.
    wait(300);
    const frame = Buffer.from(board.pixels);
    dark();
    tap(233, 233);
    assert.ok(frame.equals(board.pixels), "A wake tap also toggled playback");
    dark();
    board.powerKey();
    wait(500);
    assert.ok(frame.equals(board.pixels), "PWR changed the paused frame");
    assert.equal(board.serial.match(/PWR woke the display/g)?.length, 1);
    assert.equal(board.serial.match(/Sent Play\/Pause/g)?.length, 1);
    assert.equal(board.pulses, 0);

    dark();
    chip.uart_input(Buffer.from("h\n")); // Physical remote changed the level while dark.
    wait(300);
    assert.ok(!lit());
    board.turn(-1);
    wait(1100);
    assert.ok(lit());
    assert.equal(board.pulses, 1);
    assert.match(
        board.serial,
        /Checking Denon volume after wake.*Denon reported -34\.0 dB.*Sent Denon volume -0\.5 dB to -34\.5 dB.*Denon reported -34\.5 dB/s,
    );
    assert.equal(board.serial.match(/Sent Denon volume/g)?.length, 1);
    console.log("Tap and GPIO 2 woke the display. One wake turn used a fresh level and sent one step.");
} finally {
    chip.free();
}

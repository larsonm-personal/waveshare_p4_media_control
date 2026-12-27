// Pull EN in the middle of shutdown. Exercise the ordinary room worker in
// the signed app, with settings delivered via its FAT drive and real GPIO.
import assert from "node:assert/strict";
import { openBoard } from "../test_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap, restart } = await openBoard(process.argv.slice(2));
board.allowRestart = true;
function see(pattern) {
    for (let i = 0; i < 480; ++i) {
        const match = board.serial.match(pattern);
        if (match) return match;
        if (/OTA error|Guru Meditation|abort\(\)|stack overflow/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-1350));
}
function menu() {
    see(/OTA state menu/);
    wait(180);
}
function drive() {
    board.serial = "";
    tap(233, 307);
    see(/OTA state armed 2 USB drive/);
    return JSON.parse(see(/^OTA doc scenes\.jsonc rw (.+)$/m)[1]);
}
function edit(scenes) {
    sendFile(chip, Buffer.from(JSON.stringify({ "scenes.jsonc": scenes })), "normal", "docs");
    see(/OTA state copied/);
    command("eject");
    see(/OTA state wheelReview/);
}
function command(line) {
    chip.uart_input(new TextEncoder().encode(line + "\n"));
    wait(230);
}
function open() {
    tap(233, 380);
    see(/OTA state room/);
    wait(150);
}
function readings() {
    return board.serial
        .match(/^READINGS\t.*$/gm)
        .at(-1)
        .split("\t")
        .slice(1);
}
try {
    menu();
    edit(drive().replace('"Shield"', '"Cinema"'));
    tap(313, 347);
    menu();
    assert.match(board.serial, /OTA wheel restored/);
    open();
    tap(233, 411);
    tap(130, 336, 16); // Roku changes the input and audio settings.
    see(/Roku ready/);
    const routed = readings();
    assert.match(routed[3], /Compression Low.*Dynamic Vol Light/);
    command("h");
    command("s 1 stuck");
    tap(233, 411);
    tap(233, 233);
    see(/Sent Plug B off/);
    const held = readings();
    assert.deepEqual(held.slice(4), ["Off", "On"]);
    assert.equal(held[0], "CBL/SAT");
    // During shutdown the dial suppresses player and sound details. A new
    // controller should populate those fields from the unchanged receiver.
    const expected = [held[0], held[1], routed[2], routed[3], ...held.slice(4)];
    board.turn(5); // Pulses still queued at reset must never reach the new app.
    board.powerCycle();
    menu();
    assert.match(board.serial, /OTA equipment restored/);
    assert.match(board.serial, /OTA wheel restored/);
    assert.match(board.serial, /^ROOM 1 1 1 0 1 stuck /m);
    assert.deepEqual(readings(), expected);
    open();
    wait(4300); // Beyond the old retry deadline.
    assert.equal(board.pulses, 0);
    assert.doesNotMatch(board.serial, /Sent |retry |timed out|Selected /);
    command("h"); // The physical remote subtracts 2 dB from the retained level.
    assert.match(board.serial, /Remote changed Denon volume to -36\.0 dB/);
    assert.deepEqual(readings(), expected);
    console.log(
        "EN kept the receiver, TV and blocked switch. Pending turns and shutdown requests were discarded.",
    );

    command("s 1 normal");
    tap(233, 411);
    tap(336, 130); // Fresh request for the saved Shield preset.
    see(/Cinema ready/);
    assert.match(board.serial, /Sent Denon input Media Player.*Sent Plug A on/s);
    assert.doesNotMatch(board.serial, /Sent Plug B on|Sent Denon off/);
    assert.deepEqual(readings().slice(4), ["On", "On"]);

    command("l"); // The physical receiver changes before its reply is lost.
    board.turn(-1);
    see(/Sent Denon volume/);
    restart();
    menu();
    open();
    command("h");
    assert.match(board.serial, /Remote changed Denon volume to -38\.5 dB/);
    assert.doesNotMatch(board.serial, /Sent |retry |timed out/);
    restart();
    menu();
    edit(drive().replace('"Cinema"', '"Cancelled"'));
    board.powerCycle(); // No local approval.
    menu();
    assert.doesNotMatch(board.serial, /OTA state wheelReview|OTA state applying/);
    const saved = drive();
    assert.match(saved, /"Cinema"/);
    assert.doesNotMatch(saved, /Cancelled/);
    console.log("A new scene used fresh readings. Lost reply and unapproved edit reset checks passed.");

    // Same one-time import as the PC host. Keep unknown outlets at their
    // configured default and never send a command on behalf of an observation.
    const tvSource = { input: "HDMI2", app: false };
    board.uartPeer.seed({
        on: false,
        tvOn: true,
        tvSource,
        outlets: { sub_a: true, sub_b: false, extra: true },
    });
    restart();
    menu();
    assert.match(board.serial, /OTA equipment imported/);
    open();
    assert.deepEqual(readings(), ["Standby", "On", "None", "", "On", "Off"]);
    const savedRoom = JSON.parse(board.uartPeer.saved);
    assert.deepEqual(savedRoom.outlets, { sub_a: true, sub_b: false });
    assert.deepEqual(savedRoom.tvSource, tvSource);
    assert.doesNotMatch(board.serial, /Sent |retry |timed out/);
    restart();
    menu();
    assert.match(board.serial, /OTA equipment restored/);
    assert.doesNotMatch(board.serial, /OTA equipment imported/);
    assert.deepEqual(JSON.parse(board.uartPeer.saved).tvSource, tvSource);
    console.log("PC readings seeded the signed room once. A reboot retained the simulated equipment.");

    board.uartPeer.seed({
        on: true,
        input: "BD",
        sound: "Dolby Surround",
        audio: { compression: "Medium", dynamic_volume: "Light", dynamic_eq: false, loudness: false },
    });
    restart();
    menu();
    open();
    assert.match(readings()[3], /Dolby Surround.*Compression Medium.*Dynamic Vol Light/);
    const receiver = JSON.parse(board.uartPeer.saved);
    assert.equal(receiver.dynamicEq, false);
    assert.equal(receiver.loudness, false);
    assert.doesNotMatch(board.serial, /Sent |retry |timed out/);
    console.log("Imported the receiver's listening mode and processing settings without sending commands.");
} finally {
    chip.free();
}

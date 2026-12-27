// Interrupt the station and the switch service independently. HTTPS is on
// loopback. Touch, time, room observations and retry decisions are on the P4.
import assert from "node:assert/strict";
import { openBoard } from "../test_board.mjs";

const { chip, board, wait, tap } = await openBoard(process.argv.slice(2));
function see(pattern) {
    for (let i = 0; i < 400; ++i) {
        if (pattern.test(board.serial)) return;
        if (/OTA error|Guru Meditation|abort\(\)|stack overflow/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-1200));
}
function command(line) {
    chip.uart_input(new TextEncoder().encode(line + "\n"));
    wait(240);
}
function admin() {
    see(/OTA state menu/);
    wait(180);
    board.serial = "";
    tap(233, 183);
    see(/OTA state login/);
    command("login pc");
    see(/OTA state armed/);
}
const reported = () =>
    board.serial
        .match(/^READINGS\t.*$/gm)
        .at(-1)
        .split("\t")
        .slice(1);

try {
    admin();
    command("subnet"); // The test SSID stays the same.
    see(/OTA LAN closed/);
    assert.match(board.serial, /OTA station subnet.*OTA LAN changed/s);
    admin();
    tap(233, 238); // Control the dial over Webmin.
    see(/OTA state live/);
    see(/OTA input-version [1-9]/);
    command("noip");
    see(/OTA state room/);
    wait(250);
    assert.match(board.serial, /OTA station noip.*OTA LAN closed/s);
    assert.deepEqual(reported(), ["Unknown", "Unknown", "Unknown", "", "Unknown", "Unknown"]);
    console.log("Same-SSID subnet change and lost address closed the HTTPS sessions.");

    board.serial = "";
    command("rejoin");
    const offline = Buffer.from(board.pixels);
    tap(233, 411); // Local navigation while the station is joining.
    assert.ok(!offline.equals(board.pixels));
    assert.doesNotMatch(board.serial, /OTA station online|Sent /);
    see(/OTA station online/);
    wait(300);
    assert.deepEqual(reported().slice(0, 3), ["Media Player", "On", "Shield"]);
    assert.doesNotMatch(board.serial, /Sent |OTA LAN opened/);

    // The receiver acted, the reply is lost, and further turns are pending.
    board.serial = "";
    command("l");
    board.turn(-1);
    wait(375);
    see(/Sent Denon volume .* to -32\.5 dB/);
    board.turn(-2);
    wait(125);
    command("rejoin");
    see(/Disconnected\. Cleared pending requests/);
    command("h"); // Remote changed the receiver while the dial had no address.
    assert.equal(reported()[0], "Unknown");
    wait(1450);
    assert.equal(reported()[0], "Unknown");
    see(/Reconnected\. Reading the room/);
    wait(900);
    assert.equal(reported()[0], "Media Player");
    assert.equal(board.serial.match(/Sent Denon volume/g)?.length, 1, "A queued turn escaped");
    assert.doesNotMatch(board.serial, /retry |timed out/);
    console.log("Joining left the display responsive. No queued write survived reconnection.");

    board.serial = "";
    command("outlets");
    assert.match(board.serial, /OTA switches offline/);
    assert.equal(reported()[0], "Media Player");
    assert.deepEqual(reported().slice(4), ["Unknown", "Unknown"]);
    board.turn(-1);
    wait(650);
    // Use the remote's new -34.5 dB level, even without Home Assistant.
    assert.match(board.serial, /Sent Denon volume .* to -35\.0 dB/);
    tap(233, 411);
    tap(233, 233);
    see(/Waiting for Plug A reading/);
    assert.doesNotMatch(board.serial, /Sent (Plug|Denon off)/);
    command("outlets");
    see(/OTA switches online/);
    see(/Off ready/);
    assert.match(board.serial, /Sent Plug A off.*Sent Plug B off.*Protected switches off.*Sent Denon off/s);
    console.log("HA outage left direct volume usable. Fresh switch confirmations allowed standby.");
} finally {
    chip.free();
}

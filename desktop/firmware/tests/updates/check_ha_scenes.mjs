// A real signed P4, its saved account, the ordinary dial and an HTTPS HA peer on lo0.
import assert from "node:assert/strict";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    token,
    left,
    right,
    see,
    command,
    open,
    post,
    find,
} from "./ha_board.mjs";

const optIn = () => {
    see(/OTA state menu/);
    wait(180);
    tap(233, 380);
    see(/OTA linked available/);
    assert.doesNotMatch(board.serial, /OTA linked active|OTA test-outlet|HA read /);
    command("tryha");
    see(/OTA linked active/);
};
function select(x, y) {
    board.serial = "";
    tap(233, 411);
    tap(x, y);
}
function writes() {
    assert.doesNotMatch(board.serial, /Bearer |sealed:v1:|switch\.rack_|Home Assistant model/);
    assert.ok(!board.serial.includes(token));
    return [...board.serial.matchAll(/^OTA test-outlet (.+)$/gm)].map((m) => m[1]);
}
try {
    open();
    find();
    // Deliberately swap the two identically named entries. Only rack_left starts on.
    post({ switches: { sub_b: left, sub_a: right } }, 202);
    tap(313, 347);
    optIn();
    see(/^READINGS\t.*\tOff\tOn$/m);
    assert.deepEqual(writes(), []);
    command("dropha");
    see(/without a reply/);
    select(336, 130);
    see(/Shield ready/);
    assert.match(
        board.serial,
        /Sent Plug A on via Home Assistant HTTPS.*HA write unconfirmed.*HA read Plug A on/s,
    );
    assert.deepEqual(writes(), ["2 on"]);
    select(130, 336);
    see(/Roku ready/);
    assert.deepEqual(writes(), []);
    console.log(
        "Saved roles drove their own outlets. A lost POST reply and a scene change required no duplicate writes.",
    );

    command("lagha");
    see(/previous state once/);
    command("outlets");
    see(/OTA switches offline/);
    see(/^READINGS\t.*\tUnknown\tUnknown$/m);
    select(233, 233);
    see(/Waiting for Plug A reading/);
    assert.deepEqual(writes(), []);
    command("outlets");
    see(/OTA switches online/);
    see(/Off ready/);
    assert.deepEqual(writes(), ["2 off", "1 off"]);
    assert.match(
        board.serial,
        /HA read Plug A on.*OTA test-outlet 2 off.*OTA test returned previous switch state.*HA read Plug A on.*HA read Plug A off/s,
    );
    assert.match(
        board.serial,
        /HA read Plug A off.*HA read Plug B off.*Protected switches off.*HA read Plug A off.*HA read Plug B off.*Sent Denon off/s,
    );
    console.log("The receiver waited for both HTTPS confirmations and the final post-delay recheck.");

    restart();
    optIn();
    see(/^READINGS\t.*\tOff\tOff$/m);
    assert.deepEqual(writes(), []);
    // The last off observation opens Scenes automatically.
    wait(200);
    tap(336, 130);
    see(/Shield ready/);
    assert.deepEqual(writes(), ["2 on", "1 on"]);
    command("denyha");
    see(/OTA linked stopped/);
    see(/^READINGS\t.*\tUnknown\tUnknown$/m);
    board.turn(-1);
    see(/Sent Denon volume/);
    select(233, 233);
    see(/Denon standby blocked/);
    assert.doesNotMatch(board.serial, /Sent Denon off|Sent Plug|HA read |OTA linked stopped/);
    assert.deepEqual(writes(), []);
    console.log(
        "A reset kept HA state and cleared opt-in. Revocation stopped switch requests and blocked standby.",
    );

    restart();
    open();
    find(""); // Saved token, new assignment. Leave the first required role unlinked.
    post({ switches: { sub_b: right } }, 202);
    tap(313, 347);
    optIn();
    see(/^READINGS\t.*\tUnknown\tOn$/m);
    select(233, 233);
    see(/Denon standby blocked/);
    assert.match(board.serial, /Read retry 2\/2 .*Waiting for Plug A reading/);
    assert.doesNotMatch(board.serial, /Sent Denon off|Sent Plug/);
    assert.deepEqual(writes(), []);
    console.log("An unlinked required role stayed unknown through the retry limit.");
} finally {
    chip.free();
}

import assert from "node:assert/strict";
import { openBoard } from "./test_board.mjs";

const { chip, board, wait, tap, sample, compareNative, restart } = await openBoard(process.argv.slice(2));
const state = () =>
    board.serial
        .split(/\r?\n/)
        .filter((line) => line.startsWith("STEP "))
        .at(-1) || "";
const writes = () => board.serial.match(/Denon simulator received GET .+/g) || [];

function expect(pattern, limit = 4000) {
    for (let i = 0; i < limit && !pattern.test(state()); i += 125) wait(125);
    assert.match(state(), pattern);
    wait(175); // Allow LVGL to flush the new pixels.
}
function start(scenario) {
    expect(/normal\|open\|Ready to arm\|-45\.0/);
    assert.ok(board.ready);
    sample();
    if (scenario !== "normal") {
        chip.uart_input(new TextEncoder().encode(scenario + "\n"));
        expect(new RegExp(scenario + "\\|open\\|"));
    }
}
function arm() {
    tap(233, 55);
    assert.match(state(), /\|Armed +10 s\|/);
}
function turn(n) {
    board.turn(n);
    wait(350);
    sample("k " + n);
}
function finish(expectedWrites) {
    const elapsed = state().split("|").at(-1);
    assert.match(elapsed, /^\d+ ms$/);
    assert.ok(board.serial.includes("(" + elapsed + " from gesture)"));
    // Another gesture and a full poll must never issue a second command.
    tap(233, 55);
    turn(-3);
    wait(1250);
    assert.match(state(), /\|locked\|/);
    assert.equal(state().split("|").at(-1), elapsed);
    assert.equal(writes().length, expectedWrites);
    if (expectedWrites)
        assert.equal(
            writes()[0],
            "Denon simulator received GET /goform/formiPhoneAppVolume.xml?1+-45.5 (write 1)",
        );
    assert.doesNotMatch(board.serial, /Unexpected Denon request|Guru Meditation|assert failed|abort\(\)/);
    compareNative();
}

try {
    start("normal");
    arm();
    restart(); // An armed gesture cannot survive reboot.
    start("normal");
    turn(-2);
    arm();
    tap(233, 55); // Cancel with a separate tap.
    turn(-1);
    arm();
    turn(1); // A turn up cancels rather than raising volume.
    arm();
    wait(10100);
    sample("expire");
    assert.match(state(), /Ready to arm/);
    assert.equal(writes().length, 0);
    arm();
    board.turn(-6); // Multiple GPIO pulses request a single half step.
    expect(/Step confirmed\|-45\.5/);
    sample("k -6", "ack");
    assert.match(
        board.serial,
        /Sent Denon volume -0\.5 dB to -45\.5 dB via HTTP.*Denon confirmed -45\.5 dB/s,
    );
    finish(1);

    restart();
    start("remote");
    arm();
    board.turn(-1);
    expect(/No step sent\|-47\.0/);
    sample("k -1", "blocked");
    assert.doesNotMatch(board.serial, /Sent Denon volume/);
    finish(0);

    restart();
    start("guard");
    arm();
    board.turn(-1);
    for (let i = 0; i < 20 && !board.serial.includes("holding final check"); ++i) wait(100);
    assert.match(board.serial, /Denon simulator holding final check/);
    board.turn(1);
    expect(/No step sent\|-45\.0/);
    sample("k -1", "k 1", "reversed");
    assert.doesNotMatch(board.serial, /Sent Denon volume/);
    finish(0);

    restart();
    start("delayed");
    arm();
    board.pointer({ x: 233, y: 410 });
    board.pointer(null);
    expect(/Step confirmed\|-45\.5/);
    sample("t 233 410", "delayed", "lower");
    assert.match(board.serial, /readback retry 1\/2.*Denon confirmed/s);
    assert.doesNotMatch(board.serial, /readback retry 2\/2/);
    finish(1);

    restart();
    start("late");
    arm();
    board.turn(-1);
    expect(/Not confirmed\|-45\.5/, 5500);
    sample("k -1", "delayed", "read", "late");
    assert.match(board.serial, /readback retry 1\/2.*readback retry 2\/2.*timed out.*now reports -45\.5/s);
    assert.doesNotMatch(board.serial, /Denon confirmed/);
    finish(1);

    restart();
    start("lost");
    arm();
    board.turn(-1);
    expect(/Not confirmed\|-45\.5/);
    sample("k -1", "lost");
    assert.doesNotMatch(board.serial, /Denon confirmed|readback retry/);
    finish(1);
    restart();
    start("disconnect");
    arm();
    board.turn(-1);
    expect(/No step sent\|-45\.0/);
    sample("k -1", "disconnect");
    assert.match(board.serial, /dropped main-zone connection/);
    finish(0);

    restart();
    start("input");
    arm();
    board.turn(-1);
    expect(/Not confirmed\|-45\.5/);
    sample("k -1", "input");
    assert.match(board.serial, /source, mode or mute changed/);
    assert.doesNotMatch(board.serial, /Denon confirmed|readback retry/);
    finish(1);

    restart();
    start("takeover");
    arm();
    board.turn(-1);
    expect(/Step confirmed\|-45\.5/);
    sample("k -1", "ack");
    const elapsed = state().split("|").at(-1);
    expect(/Confirmed -45\.5 dB\|-47\.0/);
    sample("takeover");
    assert.equal(state().split("|").at(-1), elapsed);
    assert.match(board.serial, /Denon now reports -47\.0 dB. Controls locked/);
    finish(1);
    console.log("One-step loopback passed all nine receiver responses.");
} catch (error) {
    console.error(board.serial.slice(-1700));
    throw error;
} finally {
    chip.free();
}

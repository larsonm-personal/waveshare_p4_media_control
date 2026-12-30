// End-to-end smoke test for the stock hardware image, including both drivers.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openBoard } from "./test_board.mjs";

const { chip, board, wait, tap, sample, compareNative, restart } = await openBoard(process.argv.slice(2), [
    "--board",
]);
function readings() {
    const line = board.serial.match(/^READINGS\t.*$/gm)?.at(-1);
    assert.ok(line, "The board should report its room observations");
    return line.split("\t").slice(1);
}
try {
    for (let i = 0; i < 60 && !board.ready; ++i) wait(50);
    wait(125);
    assert.match(board.serial, /Project name:\s+media_puck/);
    assert.match(board.serial, /CST9217: Resolution X: 466, Y: 466/);
    assert.ok(board.ready);
    sample();
    assert.deepEqual(readings(), [
        "Media Player",
        "On",
        "Shield",
        "Auto  /  Compression Off  /  Dynamic Vol Off",
        "On",
        "On",
    ]);
    const home = Buffer.from(board.pixels);
    wait(1000);
    assert.equal(board.serial.match(/^READINGS\t/gm).length, 1, "Don't repeat unchanged readings");
    sample(...Array(8).fill("w"));
    assert.ok(!home.equals(board.pixels), "Playback should advance without input");
    const playing = Buffer.from(board.pixels);
    const tapMs = chip.emulated_us() / 1000;
    tap(233, 233);
    assert.equal(board.serial.match(/Sent Play\/Pause to Shield/g)?.length, 1);
    const sent = board.serial.match(/OUTPUT \[(\d+) ms\] SIM +Sent Play\/Pause to Shield/);
    assert.ok(sent && Math.abs(Number(sent[1]) - tapMs) < 200, "Equipment log should follow board time");
    assert.ok(!playing.equals(board.pixels), "Touch should change the scanout");
    const paused = Buffer.from(board.pixels);
    wait(1500);
    assert.ok(paused.equals(board.pixels), "Paused video should hold its position");

    board.turn(-1);
    wait(750);
    sample("k -1", "w", "w");
    assert.match(board.serial, /Denon reported -32\.5 dB/);
    board.turn(1);
    wait(750);
    sample("k 1", "w", "w");
    assert.match(board.serial, /Denon reported -32\.0 dB/);

    tap(233, 411); // Scenes
    tap(233, 411); // Settings
    const top = Buffer.from(board.pixels);
    board.turn(-9);
    wait(550);
    sample("k -9");
    assert.ok(!top.equals(board.pixels), "Nine pulses should scroll three Settings rows");
    // Inspect the plan without selecting the scene or touching the volume.
    const scrolled = Buffer.from(board.pixels);
    const previewStart = board.serial.length;
    tap(233, 323); // Switches
    tap(233, 143); // Plug A
    const unlinked = Buffer.from(board.pixels);
    tap(233, 143); // Link outlet
    tap(233, 203); // Second Media rack outlet
    tap(233, 263); // Confirm
    assert.ok(!unlinked.equals(board.pixels), "The role should show its demo link");
    tap(233, 143); // Change outlet
    tap(233, 203); // Replace with the first Media rack outlet
    tap(233, 263);
    tap(233, 143);
    tap(233, 143); // Unlink
    tap(233, 263);
    assert.ok(unlinked.equals(board.pixels), "Unlink should restore the original role");
    board.turn(-2);
    wait(400);
    sample("k -2");
    const uses = Buffer.from(board.pixels);
    tap(233, 263); // Shield
    assert.ok(!uses.equals(board.pixels));
    tap(233, 411);
    assert.ok(uses.equals(board.pixels), "Back should restore the scene list and offset");
    tap(233, 411);
    tap(233, 411);
    assert.ok(scrolled.equals(board.pixels), "Back should restore Settings");
    assert.doesNotMatch(board.serial.slice(previewStart), /OUTPUT /);
    // A held finger moves the LCD between rows before release.
    board.pointer({ x: 233, y: 137 });
    board.pointer({ x: 233, y: 156 });
    wait(300);
    sample("d 233 137", "d 233 156");
    assert.ok(!scrolled.equals(board.pixels) && !top.equals(board.pixels));
    board.pointer({ x: 233, y: 317 });
    board.pointer(null);
    wait(500);
    sample("d 233 317", "u 233 317");
    assert.ok(top.equals(board.pixels), "Dragging back should restore every pixel");
    assert.equal(board.serial.match(/Sent Denon volume/g)?.length, 2);

    // The board's wireless helper tries the missing SDIO peer at startup.
    // Prove the UI is still usable when that finishes.
    wait(3000);
    assert.match(board.serial, /Wireless link unavailable/);
    tap(233, 411);
    assert.ok(!top.equals(board.pixels));

    // Phone adds a track title. A subsequent video source must replace it
    // with the new formats and clock, even if the phone was paused.
    tap(336, 336, 4);
    assert.match(board.serial, /Phone ready/);
    // Two clicks during a redraw must give the driver both releases.
    const reads = board.touch.reads;
    for (const x of [233, 411]) {
        board.pointer({ x, y: 233 });
        board.pointer(null);
    }
    wait(850);
    sample("t 233 233", "t 411 233");
    assert.equal(board.touch.reads - reads, 4);
    assert.match(board.serial, /Sent Play\/Pause to Phone/);
    assert.match(board.serial, /Sent Next to Phone/);
    tap(55, 233);
    tap(233, 411);
    tap(130, 336, 16);
    assert.match(board.serial, /Roku ready/);
    assert.match(readings()[3], /Compression Low.*Dynamic Vol Light/);
    tap(233, 233); // Pause before navigating away from the clock.
    assert.match(board.serial, /Sent Play\/Pause to Roku/);
    tap(233, 411);
    board.turn(-1);
    wait(750);
    sample("k -1", "w", "w");
    assert.equal(board.serial.match(/Sent Denon volume/g)?.length, 3);

    // Set Screen off to 15 s. Use the real touch driver and let the P4 time
    // out twice, once for a wake tap and once for a fresh volume adjustment.
    tap(233, 411);
    tap(233, 411);
    for (let i = 0; i < 3; ++i) tap(233, 143);
    tap(233, 411);
    tap(233, 54);
    const beforeSleep = Buffer.from(board.pixels);
    const blank = Buffer.alloc(board.pixels.length);
    wait(14200);
    sample("w 14200");
    assert.ok(!blank.equals(board.pixels), "Screen blanked too soon");
    wait(850);
    sample("w 850");
    assert.ok(blank.equals(board.pixels), "Screen should blank after 15 seconds");
    tap(233, 233);
    assert.ok(beforeSleep.equals(board.pixels), "Wake tap should restore the paused frame");
    assert.equal(board.serial.match(/Sent Play\/Pause to Roku/g)?.length, 1);
    wait(15500);
    sample("w 15500");
    assert.ok(blank.equals(board.pixels));
    board.turn(-1);
    wait(1000);
    sample("k -1", "w", "w");
    assert.ok(!blank.equals(board.pixels));
    const wake = board.serial.slice(board.serial.lastIndexOf("Checking Denon volume after wake"));
    assert.match(wake, /Denon reported -32\.5 dB.*Sent Denon volume -0\.5 dB.*Denon reported -33\.0 dB/s);
    assert.equal(board.serial.match(/Sent Denon volume/g)?.length, 4);
    // The paused Roku keeps the clock fixed through this trial. No draft edit
    // may run the scene until the first row of Review is deliberately tapped.
    const regularRoku = Buffer.from(board.pixels);
    const draftStart = board.serial.length;
    tap(233, 411);
    tap(233, 411);
    board.turn(-9);
    wait(550);
    sample("k -9");
    tap(233, 323); // Switches
    tap(233, 263); // New scene
    tap(233, 263); // Roku
    tap(233, 263); // After route
    tap(233, 203); // Remove Audio on
    tap(233, 411);
    tap(233, 203); // Before
    tap(233, 143); // Add Audio off
    tap(233, 411);
    const edited = Buffer.from(board.pixels);
    tap(233, 411);
    tap(233, 263); // Resume
    assert.ok(edited.equals(board.pixels), "Resuming must keep edited actions");
    tap(233, 323);
    assert.doesNotMatch(board.serial.slice(draftStart), /^DRAFT /m);
    tap(233, 203); // Export once, even on a double tap.
    tap(233, 203);
    const exports = board.serial.slice(draftStart).match(/^DRAFT .+$/gm);
    assert.equal(exports?.length, 1);
    const scenes = JSON.parse(
        readFileSync(new URL("../../../src/defaults/scenes.json", import.meta.url), "utf8"),
    );
    assert.deepEqual(JSON.parse(exports[0].slice(6)), {
        ...scenes.find((scene) => scene.id === "roku"),
        id: "draft",
        label: "Roku draft",
        before: ["audio_off"],
        after_route: [],
    });
    assert.doesNotMatch(board.serial.slice(draftStart), /OUTPUT /);
    tap(233, 143, 10); // Try draft
    assert.match(board.serial.slice(draftStart), /Selected Roku draft.*Roku draft ready/s);
    assert.ok(
        !regularRoku.equals(board.pixels),
        "Home should distinguish the draft on the same paused player",
    );
    tap(233, 411);
    // Native taps advance only 1 ms. Allow the 3 s receiver guard after wake
    // and both plug confirmations before comparing the original Roku frame.
    tap(130, 336, 28);
    assert.match(board.serial.slice(draftStart), /Roku draft ready.*Selected Roku\b.*Roku ready/s);
    assert.ok(regularRoku.equals(board.pixels), "Reselecting Roku should restore the original Home frame");
    // Both players were paused. Switching inputs must not restart either one.
    tap(233, 411);
    tap(336, 130, 12);
    assert.match(board.serial.slice(draftStart), /Shield ready/);
    tap(233, 411);
    tap(130, 336, 16);
    assert.ok(regularRoku.equals(board.pixels), "Roku should still be paused after a trip to Shield");
    assert.equal(board.serial.match(/Sent Play\/Pause to Roku/g)?.length, 1);
    testRoomEvents();
    assert.doesNotMatch(board.serial, /Guru Meditation|assert failed|abort\(\)/);
    compareNative();
    console.log(
        "Room passed. %d panel frames, %d touch reports, %d direction pulses.",
        board.frames,
        board.touch.reads,
        board.pulses,
    );
    testDisplayStorage();
    testSceneReplacement();
} catch (error) {
    console.error(board.serial.slice(-1200));
    throw error;
} finally {
    chip.free();
}

function testDisplayStorage() {
    function rebootToSettings() {
        restart();
        for (let i = 0; i < 60 && !board.ready; ++i) wait(50);
        assert.ok(board.ready);
        wait(125);
        assert.match(board.serial, /^ROOM .* independent 1$/m);
        tap(233, 411);
        tap(233, 411);
        assert.doesNotMatch(board.serial, /OUTPUT |Guru Meditation|assert failed|abort\(\)/);
    }
    function scroll(rows) {
        const steps = rows * 3;
        board.turn(steps);
        wait(550);
        sample("k " + steps);
    }
    rebootToSettings();
    const defaults = Buffer.from(board.pixels);
    for (const y of [143, 203, 263, 323]) tap(233, y);
    const timers = Buffer.from(board.pixels);
    scroll(-2);
    tap(233, 263); // Audio format
    tap(233, 323); // Video format
    const toggles = Buffer.from(board.pixels);
    scroll(-4); // Switches, Network info, Save display, Restore defaults.
    assert.doesNotMatch(board.serial, /OUTPUT /);
    tap(233, 263); // Save display
    tap(233, 263);
    assert.equal(board.serial.match(/Display settings saved/g)?.length, 1);
    scroll(1);
    tap(233, 143); // Leave the video format change unsaved.
    scroll(-1);
    tap(233, 323); // Cancel a restore.
    tap(233, 411);
    compareNative();

    board.turn(1); // Stale input must disappear at restart.
    rebootToSettings();
    assert.equal(board.pulses, 0);
    assert.ok(timers.equals(board.pixels), "Both saved timers and the first two options should return");
    scroll(-2);
    assert.ok(toggles.equals(board.pixels), "Unsaved changes must not replace the saved formats");
    scroll(-4);
    tap(233, 323);
    tap(233, 263); // Confirm restore
    assert.match(board.serial, /Restored factory defaults/);
    assert.doesNotMatch(board.serial, /Sent |Selected /);
    rebootToSettings();
    assert.ok(defaults.equals(board.pixels), "A confirmed restore must survive a reboot");
    console.log("Board passed. Saved all six display choices, rebooted and restored defaults.");
}

// After the last reboot the TV is on Shield and the dial is in Settings.
// Repeat the headless worker trial through the touch controller.
function testSceneReplacement() {
    tap(233, 411); // Back to scenes
    const start = board.serial.length;
    // Select Shield again before the 750 ms Roku input change completes.
    for (const [x, y] of [
        [130, 336],
        [233, 411],
        [336, 130],
    ]) {
        board.pointer({ x, y });
        board.pointer(null);
        wait(200);
    }
    wait(1800);
    const log = board.serial.slice(start);
    assert.match(log, /Replaced pending scene with Shield.*Waiting for earlier Denon input.*Shield ready/s);
    const requests = Array.from(log.matchAll(/Sent (.+?) via /g), (match) => match[1]);
    assert.deepEqual(requests, ["Denon input CBL/SAT", "Denon input Media Player"]);
    assert.deepEqual(readings().slice(4), ["On", "On"]);
    console.log("Scene replacement passed. %s. Both outlets stayed on.", requests.join(" -> "));
}

// Start on the paused Roku. Only the simulated room receives serial
// events. Scene selection and manual recovery use the real touch driver.
function testRoomEvents() {
    function change(line, ...ticks) {
        chip.uart_input(new TextEncoder().encode(line + "\n"));
        wait(400);
        sample(line, ...ticks);
    }
    const start = board.serial.length;
    const log = () => board.serial.slice(start);
    assert.match(board.serial, /SWITCH 1 1 Plug B/);
    change("n");
    const offline = Buffer.from(board.pixels);
    change("h");
    change("i");
    assert.ok(offline.equals(board.pixels));
    assert.deepEqual(readings(), ["Unknown", "Unknown", "Unknown", "", "Unknown", "Unknown"]);
    change("n", "w"); // The phone sample was paused earlier.
    assert.deepEqual(readings().slice(0, 3), ["Bluetooth", "On", "Phone"]);
    assert.match(
        log(),
        /Disconnected.*Remote changed Denon volume.*Remote changed Denon input.*Reconnected/s,
    );
    assert.doesNotMatch(log(), /Sent |Selected /);

    change("l");
    board.turn(-1);
    wait(375);
    board.turn(-2); // Discard unsent turns when the first reply times out.
    wait(1700);
    sample("k -1", "w", "k -2", "w 1300", "w");
    assert.equal(log().match(/Sent Denon volume/g)?.length, 1);
    assert.match(log(), /Refreshing without retry.*Denon reported -35\.5 dB/s);

    change("s 1 stuck");
    tap(233, 411);
    tap(233, 233, 2);
    wait(12400);
    sample("w 4100", "w 4100", "w 4100");
    assert.match(
        log(),
        /Write retry 1\/2.*Write retry 2\/2.*Plug B timed out on attempt 3\/3\. Denon standby blocked/s,
    );
    assert.deepEqual(readings().slice(4), ["Off", "On"]); // An off request alone can't change the reading.
    change("s 1 normal");
    assert.equal(log().match(/Sent Plug B off/g)?.length, 3);
    assert.doesNotMatch(log(), /Sent Denon off/);
    tap(233, 233, 2); // Retry off
    wait(4000);
    sample("w 3100", "w", "w", "w");
    assert.match(
        log(),
        /Manual retry of Off.*Sent Plug B off.*Protected switches off.*Sent Denon off.*Off ready/s,
    );
    assert.equal(log().match(/Sent Denon off/g)?.length, 1);
    assert.deepEqual(readings(), ["Standby", "Standby", "None", "", "Off", "Off"]);

    // Off -> Shield. The TV wakes the receiver. A direct wake would be redundant.
    const wake = board.serial.length;
    change("cec both");
    assert.match(board.serial.slice(wake), /^ROOM .* both 1$/m);
    // The Shield clock restarts after standby. Include the board's
    // 400 ms touch settling time in the four seconds replayed natively.
    board.pointer({ x: 336, y: 130 });
    board.pointer(null);
    wait(4000);
    sample("t 336 130", ...Array(32).fill("w"));
    assert.match(
        board.serial.slice(wake),
        /Sent TV on.*Observed Denon on via HDMI-CEC.*Sent Plug A on.*Shield ready/s,
    );
    assert.doesNotMatch(board.serial.slice(wake), /Sent Denon on/);
    assert.deepEqual(readings().slice(0, 3), ["Media Player", "On", "Shield"]);

    // Shield -> Phone. Even if a late monitor command arrives during the
    // guard interval, finish under the same policy that started the scene.
    tap(233, 411);
    const phone = board.serial.length;
    const trial = () => board.serial.slice(phone);
    change("cec standby");
    assert.doesNotMatch(trial(), /Sent |Selected /);
    tap(336, 336, 2);
    change("cec independent");
    assert.match(
        trial(),
        /Sent Plug A off.*Sent Plug B off.*Recheck in 3000 ms before TV off.*HDMI-CEC unchanged.*ROOM .* standby 0/s,
    );
    assert.doesNotMatch(trial(), /Sent TV off/);
    assert.deepEqual(readings().slice(4), ["Off", "Off"]);
    assert.equal(readings()[1], "On");
    // Phone ready is logged before LVGL sends the new panel frame. The
    // receiver's 125 ms polling phase can vary with the firmware build.
    for (let i = 0; i < 60 && !trial().includes("Phone ready"); ++i) wait(125);
    wait(125);
    sample("w 3000", ...Array(30).fill("w"));
    assert.match(
        trial(),
        /Sent TV off.*Observed Denon off via HDMI-CEC.*Sent Denon on.*Sent Denon input Bluetooth.*Sent Plug A on.*Sent Plug B on.*Phone ready/s,
    );
    assert.equal(trial().match(/Sent Denon on/g)?.length, 1);
    assert.match(trial(), /Phone ready.*ROOM .* standby 1/s);
    assert.deepEqual(readings(), ["Bluetooth", "Standby", "Phone", "Stereo  /  Dynamic Vol Off", "On", "On"]);
}

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { openBoard } from "./test_board.mjs";

const { chip, board, wait, tap, sample, compareNative, restart } = await openBoard(process.argv.slice(2));
const row = (n) => tap(233, 143 + (n - 1) * 60);
const lastState = () =>
    board.serial
        .split(/\r?\n/)
        .filter((s) => s.startsWith("HID "))
        .at(-1);
function peer(line) {
    chip.uart_input(new TextEncoder().encode(line + "\n"));
    wait(325);
    sample(line);
}
// Use the monitor's actual virtual peripheral. Only the P4 knows which
// combinations are shortcuts. Replay the same input in the native display trace.
const keyboardReport = runInNewContext(
    readFileSync(new URL("../monitor/keyboard.js", import.meta.url), "utf8") + "\nkeyboardReport",
);
function checkKeyboard(layout) {
    const ctrl = 224,
        rightShift = 229,
        rightCtrl = 228,
        alt = 226,
        comma = 54,
        one = 30;
    const keys = (...usages) => peer(keyboardReport(layout, usages));
    const before = board.serial.length;
    peer("kbd " + layout);
    keys();
    keys(ctrl);
    keys(ctrl, comma);
    keys(ctrl, comma); // Same held key, including a spurious report between repeats.
    peer("kbd 0701"); // Consumer Control
    peer("kbd 040000000000000000");
    keys(ctrl, comma);
    keys(ctrl);
    keys(ctrl, one);
    keys();
    keys(79); // Setup owns the keyboard.
    keys();
    keys(one);
    keys(ctrl, one); // Too late
    keys();
    keys(alt, ctrl, one);
    keys();
    keys(ctrl, comma, one);
    keys(ctrl, comma);
    keys();
    keys(ctrl, one, comma, 4, 5, 6, 7, 8); // Array rollover or bitmap chord
    keys(ctrl, one);
    keys();
    keys(alt, rightShift, comma);
    keys();
    keys(rightCtrl, one);
    peer("kbd drop");
    keys();
    peer("kbd " + layout);
    keys(ctrl, comma); // Already down when the link came back
    keys();
    keys(ctrl, comma);
    keys();
    assert.deepEqual(
        board.serial.slice(before).match(/^KBD .+$/gm),
        [
            "KBD ready",
            "KBD 1 Ctrl 54",
            "KBD 2 Ctrl 30",
            "KBD 3 Alt+Shift 54",
            "KBD 4 Ctrl 30",
            "KBD disconnected",
            "KBD ready",
            "KBD 1 Ctrl 54",
        ],
        layout,
    );
    assert.doesNotMatch(board.serial.slice(before), /OUTPUT .* Sent /);
}

const keys = (...usages) => peer(keyboardReport("array", usages));

function checkShieldSubscription() {
    const before = board.serial.length;
    let cursor = before;
    function reports() {
        const lines = board.serial.slice(cursor);
        cursor = board.serial.length;
        return [...lines.matchAll(/OUTPUT \[(\d+) ms\].*Bluetooth HID report 2 link (\d+) byte (\d+)/g)].map(
            ([, at, link, byte]) => ({ at: Number(at), link: Number(link), byte: Number(byte) }),
        );
    }
    function expect(link, ...bytes) {
        assert.deepEqual(
            reports().map((r) => [r.link, r.byte]),
            bytes.map((byte) => [link, byte]),
        );
    }
    // Deliver a disconnect immediately behind a press, before its scheduled key-up.
    function interrupt(event) {
        peer(keyboardReport("array", [79]) + "\n" + event);
    }
    peer("kbd array");
    keys();
    keys(41); // Back, launcher Home and Select must not collapse to one key.
    keys();
    keys(74);
    keys();
    keys(40);
    wait(500);
    keys();
    expect(1, 32, 0, 64, 0, 16, 0);
    keys(79);
    keys(79); // Operating system repeat report
    wait(350);
    keys();
    const held = reports();
    assert.ok(held.length === 6 || held.length === 8, JSON.stringify(held));
    for (const [i, r] of held.entries()) {
        assert.equal(r.link, 1);
        assert.equal(r.byte, i % 2 ? 0 : 8);
        if (i && !(i % 2)) assert.ok(r.at - held[i - 2].at >= (i === 2 ? 500 : 180));
    }
    interrupt("kbd drop");
    wait(600);
    expect(1, 8, 0);
    peer("kbd array");
    keys(79); // Already down at keyboard reconnect
    keys();
    assert.deepEqual(reports(), []);
    interrupt("player");
    peer("player");
    keys(79); // Still down after reusing the Shield connection
    wait(600);
    keys();
    assert.deepEqual(
        reports().map((r) => [r.link, r.byte]),
        [
            [1, 8],
            [2, 0],
        ],
    );
    keys(79);
    keys();
    expect(2, 8, 0);
    assert.doesNotMatch(board.serial.slice(before), /to Phone|Android TV Remote/);
}

function checkDirectPhone() {
    const before = board.serial.length;
    const output = () => board.serial.slice(before);
    const count = (match) => [...output().matchAll(match)].length;
    peer("receiver"); // Leave the LAN and both Bluetooth connections intact.
    wait(5500);
    assert.match(lastState(), /online receiver-off.*\|Routing paused\|/);
    peer("tap");
    tap(233, 233);
    assert.match(lastState(), /\|Phone\|Phone remote/);
    assert.doesNotMatch(output(), /Sent /);
    peer("hold");
    assert.equal(count(/Sent Play\/Pause to Phone/g), 1);
    assert.equal(count(/Released key on Phone/g), 0);
    peer("receiver");
    wait(900);
    assert.doesNotMatch(lastState(), /Phone remote|Routing paused/);
    assert.equal(count(/Released key on Phone/g), 1);
    peer("hold"); // Only the physical release. Recovery already sent neutral.
    assert.equal(count(/Sent Play\/Pause to Phone/g), 1);
    assert.equal(count(/Released key on Phone/g), 1);
    peer("tap");
    assert.equal(count(/Sent Play\/Pause to Phone/g), 2);
    assert.equal(count(/Released key on Phone/g), 2);
    assert.doesNotMatch(output(), /Sent Denon| to Shield|TV power/);
}

function checkDirectShield() {
    const before = board.serial.length;
    const choose = () => {
        assert.match(lastState(), /\|Routing paused\|/);
        tap(233, 55);
        assert.match(lastState(), /\|Direct Shield\|.*\|Shield \/ Bluetooth$/);
    };
    peer("receiver"); // Denon alone, with the LAN still up
    assert.match(lastState(), /online receiver-off/);
    keys(79);
    choose();
    keys(79);
    keys();
    assert.doesNotMatch(board.serial.slice(before), /Sent /);
    tap(121, 139);
    tap(345, 139);
    tap(233, 233);
    tap(233, 55); // Done
    choose();
    peer("player");
    assert.match(lastState(), /\|Routing paused\|/);
    peer("player");
    choose();
    keys(82);
    peer("receiver");
    wait(900);
    keys();
    assert.doesNotMatch(lastState(), /Direct Shield|Routing paused/);
    peer("lan");
    choose();
    keys(81);
    peer("lan");
    wait(900);
    keys();
    assert.doesNotMatch(lastState(), /Direct Shield|Routing paused/);
    const log = board.serial.slice(before);
    assert.deepEqual(
        [...log.matchAll(/report 2 link \d+ byte (\d+)/g)].map((m) => Number(m[1])),
        [32, 0, 64, 0, 16, 0, 0, 1, 0, 2, 0],
    );
    assert.doesNotMatch(log, /to Phone|Android TV Remote/);
}

function checkNavigation() {
    const before = board.serial.length;
    const presses = () =>
        board.serial.slice(before).match(/Sent (?:Up|Down|Left|Right|Back|Home|OK) to \w+ via [^\r\n]+/g) ||
        [];
    peer("kbd array");
    keys();
    keys(224, 79);
    keys(79); // Releasing Ctrl first must not leak an arrow.
    keys();
    peer("ignore");
    keys(79);
    peer("follow");
    keys(79);
    keys();
    tap(233, 411);
    keys(41); // Local Escape, including the held report on Home.
    keys(41);
    keys();
    assert.deepEqual(presses(), []);
    keys(79);
    tap(233, 411);
    tap(130, 336, 14);
    keys(79);
    keys();
    assert.equal(presses().length, 1);
    assert.match(presses()[0], /^Sent Right to Shield via Bluetooth HID report 2 link \d+ byte 8$/);
    assert.match(lastState(), /\|Roku$/);
    keys(79);
    keys();
    peer("keypad");
    tap(121, 139);
    tap(345, 139);
    tap(233, 55); // Done is local.
    assert.deepEqual(
        presses().slice(1),
        ["Right", "Back", "Home"].map((key) => "Sent " + key + " to Roku via IR recorder"),
    );
    peer("handheld"); // A receiver change to Phone cancels navigation.
    wait(1500);
    keys(79);
    keys();
    assert.equal(presses().length, 4);
    peer("handheld"); // Blu-ray
    wait(1000);
    peer("handheld"); // Shield
    wait(1500);
    keys(80);
    peer("handheld"); // Hold Left across a manual Shield -> Roku change.
    wait(1500);
    keys(80);
    keys();
    assert.equal(presses().length, 5);
    assert.match(presses().at(-1), /^Sent Left to Shield via Bluetooth HID report 2 link \d+ byte 4$/);
    keys(80);
    keys();
    assert.equal(presses().at(-1), "Sent Left to Roku via IR recorder");
    peer("lan");
    keys();
    keys(82);
    peer("lan");
    wait(1500);
    keys(82);
    keys();
    assert.equal(presses().length, 6);
}

function start() {
    for (let i = 0; i < 55 && !board.ready; ++i) wait(100);
    wait(250);
    assert.ok(board.ready);
    assert.match(lastState(), /Choose a device/);
    sample();
}

try {
    start();
    const fresh = Buffer.from(board.pixels);
    checkKeyboard("array");
    checkKeyboard("bitmap");
    assert.ok(fresh.equals(board.pixels), "Keyboard probe changed the pairing screen");
    row(1);
    peer("wrong");
    assert.match(lastState(), /Phone\|482 160/);
    row(3); // Even an accidental acceptance must not link a mismatched peer.
    assert.match(lastState(), /Code mismatch/);
    row(1);
    peer("match");
    assert.match(lastState(), /Phone\|481 260/);
    row(3);
    assert.match(lastState(), /Phone paired/);
    row(3);
    row(2);
    peer("prev"); // Test report only. Bind Previous to Play/Pause.
    assert.match(lastState(), /Clicker linked/);
    peer("lan"); // LAN fails during setup, while the phone is still linked.
    row(4);
    const choose = Buffer.from(board.pixels);
    peer("tap");
    board.turn(-1);
    wait(250);
    sample("k -1");
    assert.ok(choose.equals(board.pixels));
    tap(233, 233);
    assert.match(lastState(), /\|Phone\|Phone remote/);
    assert.doesNotMatch(board.serial, /OUTPUT .* Sent /);
    tap(233, 233);
    assert.match(board.serial, /Sent Play\/Pause to Phone via Bluetooth HID/);
    assert.match(board.serial, /Released key on Phone/);
    peer("hold");
    assert.match(lastState(), /2 presses +\/ +1 release/);
    peer("clicker");
    assert.match(lastState(), /2 presses +\/ +2 releases/);
    peer("clicker");
    tap(233, 411);
    assert.ok(choose.equals(board.pixels));
    compareNative();

    // Home now shows a moving timeline. Verify the outputs against the
    // emulated clock, independent of how long the native replay took.
    peer("lan");
    wait(500);
    assert.match(lastState(), /\|Phone\|/);
    board.turn(-1);
    wait(600);
    assert.match(board.serial, /Sent Denon volume -0\.5 dB/);
    peer("hold");
    peer("lan");
    assert.match(lastState(), /3 presses +\/ +3 releases/);
    peer("lan");
    peer("hold"); // Release after reconnect must not re-send the key.
    assert.equal(board.serial.match(/Sent Play\/Pause/g)?.length, 3);

    checkDirectPhone();
    tap(233, 411); // Scenes
    tap(233, 411); // Settings in this build opens Bluetooth
    row(2);
    peer("match");
    row(3);
    assert.match(lastState(), /Shield paired/);
    row(4);
    assert.match(lastState(), /\|Phone\|/);
    const startSwitch = board.serial.length;
    peer("hold");
    tap(233, 411);
    tap(336, 130, 14);
    assert.match(
        board.serial.slice(startSwitch),
        /Sent Play\/Pause to Phone.*Released key on Phone.*Shield ready/s,
    );
    assert.match(lastState(), /\|Shield\|/);
    peer("hold");
    assert.doesNotMatch(board.serial.slice(startSwitch), /Sent .* to Shield via Bluetooth/);
    peer("tap");
    assert.match(board.serial.slice(startSwitch), /Sent Play\/Pause to Shield.*Released key on Shield/s);
    assert.doesNotMatch(board.serial, /Guru Meditation|assert failed|abort\(\)/);
    checkShieldSubscription();
    const remaining = [...board.serial.matchAll(/Keyboard stack (\d+)/g)].map((m) => Number(m[1]));
    assert.ok(remaining.length && Math.min(...remaining) >= 1024, "Low keyboard task stack");
    console.log("Keyboard task had at least %d bytes free.", Math.min(...remaining));
    checkDirectShield();
    checkNavigation();
    peer("receiver");
    tap(233, 55);
    assert.match(lastState(), /Direct Shield/);
    peer("handheld"); // A scene change ends direct control even before the next receiver poll.
    assert.match(lastState(), /Routing paused/);
    restart();
    start();
    assert.ok(fresh.equals(board.pixels), "Restart retained a simulated pairing");
    row(4);
    tap(233, 411);
    tap(336, 130, 14);
    peer("kbd array");
    keys();
    keys(79);
    keys();
    assert.match(board.serial, /Sent Right to Shield via Android TV Remote model/);
    assert.doesNotMatch(board.serial, /Guru Meditation|assert failed|abort\(\)/);
    console.log(
        "Bluetooth simulation passed keyboard, pairing, clicker, Shield routing, repeats, disconnect and restart checks.",
    );
} catch (error) {
    // Keep the fault and registers ahead of the IDF stack dump.
    console.error(board.serial.slice(-9000));
    throw error;
} finally {
    chip.free();
}

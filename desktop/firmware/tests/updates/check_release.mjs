// Run the signed board profile with the stock touch, knob and ROM models.
// The fixture supplies broken slot headers or a pending boot selection.
import assert from "node:assert/strict";
import { dirname } from "node:path";
import { readFileSync } from "node:fs";
import { serialPlan } from "../../emulator/serial_plan.mjs";
import { breakBoot, flashLayout, restoreSerial } from "../../emulator/recovery.mjs";
import { openBoard } from "../test_board.mjs";

const [emulator, image, mode, version, build] = process.argv.slice(2);
const { chip, board, wait, tap, restart, scrollToEnd } = await openBoard([emulator, image]);

function boot(slot, pending) {
    for (let i = 0; i < 100 && !board.ready; ++i) wait(50);
    assert.ok(board.ready, board.serial.slice(-600));
    const report = "OTA boot " + version + " " + build + " ota_" + slot + " pending=" + Number(pending);
    for (let i = 0; i < 120 && !board.serial.includes(report); ++i) wait(50);
    assert.ok(board.serial.includes(report), board.serial.slice(-900));
    wait(250);
    assert.doesNotMatch(board.serial, /Simulated room|^ROOM |OTA state menu|abort\(\)|Guru Meditation/m);
}

function settings() {
    tap(233, 380); // Unconfigured Wi-Fi starts on Setup & updates. Open the dial.
    tap(233, 411); // Scenes
    tap(299, 411); // Settings gear. The middle of this bar opens Preview.
    return Buffer.from(board.pixels);
}

try {
    if (mode === "serial") {
        boot(0, false);
        // The unprovisioned release can offer local recovery but must
        // refuse to open a credential form or a Wi-Fi listener.
        const menu = Buffer.from(board.pixels);
        tap(233, 183); // Phone setup
        const access = Buffer.from(board.pixels);
        assert.ok(!access.equals(menu), "Phone setup did not open");
        tap(315, 357); // Set Wi-Fi
        const invite = Buffer.from(board.pixels);
        assert.ok(!invite.equals(access), "Wi-Fi action did not open");
        tap(316, 350); // Start
        const refused = Buffer.from(board.pixels);
        assert.ok(!refused.equals(invite) && !refused.equals(menu));
        assert.doesNotMatch(board.serial, /Webmin ready|esp_https_server: Starting server/);
        tap(233, 345); // Protected storage required, Done
        assert.ok(menu.equals(board.pixels), "Setup did not return to the maintenance menu");
        const defaults = settings();
        tap(233, 143); // Change screen timeout.
        const timeout = Buffer.from(board.pixels);
        assert.ok(!timeout.equals(defaults), "Screen timeout did not change in Settings");
        tap(233, 203); // Change deep sleep independently.
        const changed = Buffer.from(board.pixels);
        assert.ok(!changed.equals(timeout), "Deep sleep did not change independently in Settings");
        // The live dial persists display changes immediately.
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
        for (let i = 0; i < 50 && !board.serial.includes("OTA reset"); ++i) wait(50);
        board.allowRestart = false;
        assert.match(board.serial, /OTA defaults requested/);
        assert.match(board.serial, /OTA reset/);
        boot(0, false);
        assert.match(board.serial, /OTA defaults restored/);
        assert.ok(settings().equals(defaults), "Defaults did not survive restart");

        // A damaged USB volume must neither block a confirmed factory reset
        // nor cause the next successful edit to be forgotten on every boot.
        tap(233, 143);
        assert.ok(timeout.equals(board.pixels));
        const damaged = chip.flash_state();
        const { drive, remotes } = flashLayout;
        assert.ok(drive > flashLayout.second && remotes <= damaged.length);
        assert.equal(remotes - drive, 10 * 1024 * 1024);
        damaged.fill(0, drive, remotes);
        chip.load_firmware(damaged);
        board.powerCycle();
        boot(0, false);
        assert.ok(settings().equals(timeout), "USB damage changed the active wheel");
        restart();
        boot(0, false);
        tap(233, 183); // Phone setup
        tap(233, 287); // Factory reset
        tap(316, 350); // Continue
        board.allowRestart = true;
        board.serial = "";
        tap(151, 350); // Erase
        for (let i = 0; i < 50 && !board.serial.includes("OTA reset"); ++i) wait(50);
        board.allowRestart = false;
        assert.match(board.serial, /OTA reset/);
        boot(0, false);
        assert.ok(settings().equals(defaults), "Damaged USB volume prevented reset");
        assert.equal(chip.flash_state()[drive], 0, "Reset reformatted a damaged volume");
        tap(233, 143);
        restart();
        boot(0, false);
        assert.ok(settings().equals(timeout), "Reset repeated after a successful boot");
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

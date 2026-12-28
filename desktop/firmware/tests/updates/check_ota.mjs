// End-to-end through ROM, virtual flash, SDMMC, LVGL and the touch driver.
// Commands to the mock PC can supply a file or disconnect, never approve.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { openBoard } from "../test_board.mjs";
import { flashLayout, breakBoot, restoreSerial } from "../../emulator/recovery.mjs";
import { serialPlan } from "../../emulator/serial_plan.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const [emulator, image, remotes] = process.argv.slice(2);
const read = (name) => readFileSync(resolve(dirname(image), name));
const first = read("trial-1.0.0.bin"),
    second = read("trial-1.1.0.bin");
const rebuild = read("trial-1.0.0-rebuild.bin"),
    longest = read("trial-9999.9999.9999.bin");
const buildId = (bytes) => bytes.subarray(176, 182).toString("hex");
const { chip, board, wait, tap, restart, scrollToEnd } = await openBoard([emulator, image], [], remotes);
board.allowRestart = true;
const command = (line) => chip.uart_input(new TextEncoder().encode(line + "\n"));
const paths = { lan: 183, usb: 245, drive: 307 };
let provisioned = false;

function until(pattern) {
    for (let n = 0; n < 1600; ++n) {
        if (pattern.test(board.serial)) return;
        if (/OTA error|abort\(\)|Guru Meditation|assert failed/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Expected " + pattern + "\n" + board.serial.slice(-1600));
}

function menu(version, slot, pending = false, image = version === "1.0.0" ? first : second) {
    until(/OTA state menu/);
    wait(180);
    if (provisioned) assert.match(board.serial, /OTA WiFi restored/, "Saved Wi-Fi could not be unlocked");
    const boot = board.serial.match(/OTA boot (\S+) (\w+) ota_(\d) pending=(\d)/);
    assert.ok(boot, board.serial.slice(-800));
    assert.equal(boot[1], version);
    assert.equal(boot[2], buildId(image));
    assert.equal(Number(boot[3]), slot);
    assert.equal(boot[4], pending ? "1" : "0");
    if (pending) assert.ok(board.serial.includes("OTA confirmed ota_" + slot));
    assert.doesNotMatch(board.serial, /Sent .* to |Guru Meditation|assert failed|abort\(\)/);
    console.log("Running", version, boot[2], "slot", slot, pending ? "confirmed" : "stable");
}

function send(path, file, fault = "normal") {
    board.serial = "";
    tap(233, paths[path]);
    if (path === "lan") {
        until(/OTA state login/);
        until(/OTA LAN retry 0\b/);
        command("login pc");
        until(/OTA HTTPS login 200/);
    }
    until(/OTA state armed/);
    sendFile(chip, file, fault);
}
function eject() {
    until(/OTA state copied/);
    wait(250);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
    command("eject");
}
function reviewNetwork() {
    board.serial = "";
    tap(233, paths.drive);
    until(/OTA state armed 2 USB drive/);
    sendFile(chip, readFileSync(new URL("../../../../wifi.example.json", import.meta.url)), "normal", "edit");
    eject();
    until(/OTA state wifiReview/);
}
function moveDetailsButton() {
    board.serial = "";
    tap(233, paths.drive);
    until(/OTA state armed 2 USB drive/);
    const [, text] = board.serial.match(/^OTA doc pages\/setup\/review\.jsonc rw (.+)$/m);
    const buttons = JSON.parse(JSON.parse(text).replace(/^\/\/.*$/gm, ""));
    Object.assign(
        buttons.find((b) => b.action === "details"),
        { center: [-136, 102], size: [112, 46] },
    );
    const changes = {
        "pages/setup/review.jsonc": JSON.stringify(buttons),
        "pages/shortcuts.jsonc": JSON.stringify([{ mods: ["ctrl"], key: "1", bind: "play/pause" }]),
    };
    sendFile(chip, Buffer.from(JSON.stringify(changes)), "normal", "docs");
    eject();
    until(/OTA state wheelReview/);
    assert.match(board.serial, /OTA wheel review pages, setup/);
    wait(200);
    tap(313, 347);
    menu("1.0.0", 0);
}
function preview(source, kind, current, next) {
    until(/OTA (preview|monitor) \{.*\}\r?\n/);
    wait(220);
    const [, event, json] = board.serial.match(/OTA (preview|monitor) (\{.*\})/);
    assert.equal(event, source === "USB drive" ? "monitor" : "preview");
    const offer = JSON.parse(json);
    assert.equal(offer.product, "Media puck");
    assert.equal(offer.profile, "ota-simulator");
    assert.equal(offer.channel, "Test");
    assert.equal(offer.board, "Waveshare P4 Knob 1.75");
    assert.equal(offer.kind, kind);
    assert.equal(offer.source, source);
    assert.equal(offer.verification, "pending");
    assert.equal(offer.bytes, next.length);
    assert.equal(offer.sha256, createHash("sha256").update(next).digest("hex"));
    for (const [id, bytes] of [
        [offer.current, current],
        [offer.proposed, next],
    ]) {
        const field = (start) => bytes.toString("ascii", start, bytes.indexOf(0, start));
        assert.equal(id.version, field(48));
        assert.equal(id.build, buildId(bytes));
        assert.equal(id.sdk, field(144));
        assert.equal(id.built, field(364));
        assert.equal(id.summary, field(388));
        assert.deepEqual([id.layout, id.firstSettings, id.lastSettings], [3, 1, 1]);
    }
    assert.doesNotMatch(board.serial, /OTA USB FINISH OK|OTA state installing|OTA confirmed/);
    console.log("Reviewed", source, kind, offer.current.version, offer.proposed.version);
}
function cancelReview() {
    tap(310, 342);
    until(/OTA cancelled/);
    until(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA state installing|OTA USB FINISH OK/);
}
function approve() {
    until(/OTA offer/);
    wait(250);
    assert.doesNotMatch(board.serial, /OTA state installing|OTA restart/);
    tap(233, 401);
}
function rejected(reason) {
    until(/OTA error/);
    assert.ok(board.serial.includes("OTA error " + reason), board.serial.slice(-600));
    assert.doesNotMatch(board.serial, /OTA restart|OTA confirmed/);
    console.log("Rejected:", reason);
    wait(160);
    tap(233, 337);
    until(/OTA state menu/);
}
function settings() {
    tap(233, 380); // Return to the ordinary simulated room.
    tap(233, 411);
    tap(233, 411);
    return Buffer.from(board.pixels);
}

try {
    menu("1.0.0", 0);
    // Provision first. Every following boot, including rollback and serial
    // recovery, must still be able to unlock this puck's network settings.
    reviewNetwork();
    wait(150);
    tap(313, 347);
    until(/OTA WiFi saved sealed:v1/);
    until(/OTA state menu/);
    provisioned = true;
    wait(200);
    const defaults = settings();
    tap(233, 143);
    const changed = Buffer.from(board.pixels);
    assert.ok(!defaults.equals(changed));
    scrollToEnd();
    tap(233, 263);
    tap(233, 263);
    assert.match(board.serial, /Display settings saved/);
    restart();
    menu("1.0.0", 0);

    send("usb", first);
    rejected("Already installed");
    // Invalid identity must fail during preflight, even with just the prefix.
    for (const [offset, reason] of [
        [288, "Invalid release record"], // Magic
        [292, "Invalid release record"], // Record version
        [298, "Incompatible layout"], // Settings minimum
        [304, "Wrong board"],
        [336, "Wrong firmware profile"],
    ]) {
        const wrong = Buffer.from(second.subarray(0, 448));
        wrong[offset] += 1;
        send("usb", wrong);
        rejected(reason);
    }
    // A full flash image includes the bootloader and partition table. If it no
    // longer fits an app slot, the USB receiver rejects its length first.
    const merged = read("board-merged.bin");
    if (merged.length > flashLayout.slotBytes) {
        send("usb", merged);
        rejected("Invalid size");
    }
    send("usb", merged.subarray(0, 448));
    rejected("Incompatible app");
    send("usb", read("media_puck.bin")); // Correct identity but unsigned.
    approve();
    rejected("Verification failed");
    send("usb", second, "short");
    rejected("Length mismatch");
    send("usb", read("other-key.bin"));
    approve();
    rejected("Verification failed");
    restart();
    menu("1.0.0", 0);

    moveDetailsButton();
    send("usb", second, "packet");
    rejected("USB frame rejected");
    send("usb", longest);
    preview("USB tool", "Update", first, longest);
    // The client cannot approve, switch transports, or replace a pending file.
    const beforeApproval = Buffer.from(chip.flash_state().subarray(0x1d000, 0x1f000));
    for (const line of [
        "approve",
        "input 1 touch 233 401 233 401", // A previous Webmin gesture aimed at Install.
        "kbd array",
        "kbd 0001001e0000000000", // Bound Ctrl+1 on the keyboard.
        "cable",
        "file 512 512 normal",
    ]) {
        const at = board.serial.length;
        command(line);
        wait(200);
        assert.match(board.serial.slice(at), /OTA busy/);
    }
    assert.equal(board.serial.match(/OTA offer/g)?.length, 1);
    assert.doesNotMatch(board.serial, /OTA bulk ready|OTA state installing|OTA USB FINISH OK/);
    assert.ok(beforeApproval.equals(chip.flash_state().subarray(0x1d000, 0x1f000)));
    const summary = Buffer.from(board.pixels);
    board.turn(1);
    wait(500);
    const details = Buffer.from(board.pixels);
    assert.ok(!details.equals(summary), "Wheel should reveal the full digest");
    tap(233, 401); // Install exists only on the summary, never under Details.
    assert.doesNotMatch(board.serial, /OTA state installing/);
    assert.ok(beforeApproval.equals(chip.flash_state().subarray(0x1d000, 0x1f000)));
    tap(233, 351);
    assert.ok(summary.equals(board.pixels), "Back returns to the comparison");
    tap(156, 342); // The former location cannot open Details.
    assert.ok(summary.equals(board.pixels));
    tap(97, 335);
    assert.ok(details.equals(board.pixels));
    console.log("Moved Details works. Only the local review can approve the update.");
    board.turn(-1);
    wait(500);
    assert.ok(summary.equals(board.pixels));
    cancelReview();

    send("lan", second, "offline");
    until(/OTA offer Update/);
    wait(220);
    assert.match(board.serial, /OTA HTTPS reply lost/);
    assert.doesNotMatch(board.serial, /OTA preview|OTA state installing/);
    cancelReview();
    send("lan", second, "lost");
    preview("LAN admin", "Update", first, second);
    assert.match(board.serial, /OTA HTTPS reply lost/);
    assert.match(board.serial, /OTA HTTPS status 200/);
    assert.equal(board.serial.match(/OTA HTTPS staging/g)?.length, 1);
    cancelReview();

    send("lan", second);
    until(/OTA progress 10\b/);
    command("unplug");
    rejected("Transfer cancelled");
    send("lan", second, "replay");
    preview("LAN admin", "Update", first, second);
    assert.match(board.serial, /OTA HTTPS replay 403/);
    assert.match(board.serial, /OTA LAN closed/);
    assert.equal(board.serial.match(/OTA HTTPS staging/g)?.length, 1);
    approve();
    assert.match(board.serial, /OTA HTTPS 202/);
    menu("1.1.0", 1, true);
    assert.ok(changed.equals(settings()), "Saved display settings must survive an update");
    restart();
    menu("1.1.0", 1);
    console.log("HTTPS passed, including interruption and saved display settings.");

    send("usb", first);
    preview("USB tool", "Downgrade", second, first);
    cancelReview();
    assert.match(board.serial, /OTA USB FINISH rejected/);
    send("usb", first);
    approve();
    until(/OTA boot 1\.0\.0 \w+ ota_0 pending=1/);
    restart(); // Software reset before the local health check confirms the candidate.
    menu("1.1.0", 1);
    assert.ok(changed.equals(settings()), "Rollback must retain the same settings");
    restart();
    menu("1.1.0", 1);
    send("usb", first);
    approve();
    menu("1.0.0", 0, true);
    assert.match(board.serial, /OTA USB FINISH OK/);
    console.log("USB tool passed, including cancellation and bootloader rollback.");

    send("drive", second);
    until(/OTA state copied/);
    command("unplug");
    rejected("Disconnected");
    send("drive", Buffer.alloc(flashLayout.slotBytes)); // Confirm FAT capacity without a valid app.
    eject();
    rejected("Incompatible app");
    send("drive", second, "extra");
    eject();
    rejected("Need one .bin file");
    // The file must reflect the six-value display record saved before the update.
    board.serial = "";
    tap(233, paths.drive);
    until(/OTA state armed 2 USB drive/);
    const display = JSON.parse(board.serial.match(/^OTA doc display\.jsonc rw (.+)$/m)[1]);
    const template = JSON.parse(board.serial.match(/^OTA doc display\.template\.jsonc ro (.+)$/m)[1]);
    const timer = (value) => JSON.parse(value.replace(/^\/\/.*$/gm, "")).dark_after_seconds;
    assert.notEqual(timer(display), timer(template));
    sendFile(chip, Buffer.from(JSON.stringify({ "display.jsonc": "// note\n" + display })), "normal", "docs");
    eject();
    until(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA offer|wheelReview|OTA error/);
    console.log("A comment-only edit kept the on-dial timer and ignored both leftover firmware files.");
    // An explicit network edit must offer only that edit.
    reviewNetwork();
    wait(200);
    tap(145, 347);
    until(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing|OTA WiFi saved/);
    console.log("Wi-Fi review took priority over leftover firmware files on the same volume.");
    send("drive", second, "changed");
    eject();
    preview("USB drive", "Update", first, second);
    approve();
    rejected("File changed");
    send("drive", second);
    eject();
    preview("USB drive", "Update", first, second);
    command("unplug"); // Eject already returned ownership to the P4.
    until(/review stays local/);
    approve();
    menu("1.1.0", 1, true);
    restart();
    menu("1.1.0", 1);
    assert.doesNotMatch(board.serial, /OTA offer/);
    console.log("USB drive passed, including a full 6 MiB copy, eject and reboot.");

    send("usb", first);
    approve();
    menu("1.0.0", 0, true);
    send("usb", rebuild, "finish");
    preview("USB tool", "Rebuild", first, rebuild);
    assert.notEqual(buildId(first), buildId(rebuild));
    approve();
    menu("1.0.0", 1, true, rebuild);
    assert.match(board.serial, /OTA USB FINISH lost/);
    assert.doesNotMatch(board.serial, /OTA USB FINISH OK/);
    restart();
    menu("1.0.0", 1, false, rebuild);
    console.log("Same version, distinct signed rebuild confirmed.");

    const original = readFileSync(image);
    const plan = serialPlan(dirname(image), original, "trial-1.0.0.bin");
    const before = Buffer.from(chip.flash_state());
    breakBoot(board);
    assert.match(board.serial, /slot 0 is not bootable/);
    assert.match(board.serial, /slot 1 is not bootable/);
    restoreSerial(board, original, plan);
    menu("1.0.0", 0);
    assert.ok(settings().equals(changed), "Serial repair lost saved display settings");
    const after = chip.flash_state();
    assert.ok(
        before.subarray(flashLayout.drive).equals(after.subarray(flashLayout.drive)),
        "Update volume changed",
    );
    console.log("Serial repair preserved Wi-Fi, display settings and the FAT volume after both apps failed.");
    if (remotes) {
        const expected = readFileSync(remotes);
        assert.ok(Buffer.from(after).includes(expected), "Updates or recovery changed remote artwork");
        console.log("Handset pack preserved through every update and recovery.");
    }
} finally {
    chip.free();
}

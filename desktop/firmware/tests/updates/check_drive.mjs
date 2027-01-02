import { flashLayout } from "../../emulator/recovery.mjs";
// Boot the P4 with different flash contents. Only the firmware can decide
// whether to format the drive and offer it to the host.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { crc32 } from "node:zlib";
import { dirname, resolve } from "node:path";
import { sendFile } from "../../emulator/ota_host.mjs";
import { openDriveBoard } from "./drive_board.mjs";

const profiles = resolve(import.meta.dirname, "../../../../modules/image_remote/profiles");
const inputs = process.argv.slice(2);
const { chip, board, wait, tap, command, see, selectDrive, readHandsets } = await openDriveBoard(inputs);
const candidate = readFileSync(resolve(dirname(inputs[1]), "trial-1.0.0-rebuild.bin"));
const start = flashLayout.drive,
    end = flashLayout.remotes;
const snapshot = () => Buffer.from(chip.flash_state());
const drive = (flash) => flash.subarray(start, end);

function boot(flash) {
    chip.load_firmware(flash);
    board.powerCycle();
    see(/OTA state menu/);
}

function refused() {
    selectDrive(/OTA error Drive unavailable/);
    assert.doesNotMatch(board.serial, /OTA doc |OTA state armed|OTA offer|OTA state installing/);
}

function checkOutsideDrive(before, after) {
    assert.ok(
        before.subarray(0, start).equals(after.subarray(0, start)),
        "Settings or boot partitions changed",
    );
    assert.ok(before.subarray(end).equals(after.subarray(end)), "Remote storage changed");
}

function checkMissingPartition(original) {
    // Give the bootloader a valid partition table that lacks the update label.
    const flash = Buffer.from(original);
    const table = flash.subarray(0x8000, 0x8c00);
    const label = table.indexOf("update\0");
    const trailer = table.indexOf(Buffer.from([0xeb, 0xeb]));
    assert.ok(label > 0 && trailer > label && trailer % 32 === 0);
    table.write("unused", label);
    createHash("md5")
        .update(table.subarray(0, trailer))
        .digest()
        .copy(table, trailer + 16);
    boot(flash);
    const before = snapshot();
    refused();
    assert.ok(before.equals(snapshot()), "Missing partition changed flash");
    console.log("Missing USB partition stayed private.");
}

function checkPartiallyErased(original) {
    const flash = Buffer.from(original);
    const marker = "Keep this sector";
    // Empty leading sectors alone must never authorize formatting.
    drive(flash).write(marker, 7 * 1024 * 1024);
    boot(flash);
    const before = snapshot();
    refused();
    const after = snapshot();
    checkOutsideDrive(before, after);
    assert.ok(drive(after).includes(marker));
    console.log("A partly erased drive stayed unavailable.");
}

function interruptFirstHandset() {
    wait(180);
    board.serial = "";
    board.pointer({ x: 233, y: 307 });
    board.pointer(null);
    see(/OTA doc home_assistant\.template\.jsonc ro/);
    // Catch the first profile in FAT, before the Denon long filename appears.
    const map = readFileSync(resolve(profiles, "denon-rc1262/profile.jsonc")).subarray(0, 140);
    const folder = Buffer.from("denon", "utf16le");
    for (let i = 0; i < 60; ++i) {
        const fat = drive(Buffer.from(chip.flash_state().buffer));
        if (fat.includes(map) && !fat.includes(folder)) {
            board.powerCycle();
            return;
        }
        wait(8);
    }
    assert.fail("Missed the first staged map");
}

function checkFolderConflict(prepared) {
    // Simulate a host file named REMOTES in place of the root directory.
    const flash = Buffer.from(prepared);
    const fat = drive(flash);
    const entry = fat.indexOf("REMOTES    \x10");
    assert.ok(entry >= 0 && entry % 32 === 0);
    fat[entry + 11] = 0x20;
    boot(flash);
    selectDrive();
    assert.match(board.serial, /USB handset files incomplete/);
    assert.match(board.serial, /OTA doc room\.jsonc rw/);
    checkOutsideDrive(flash, snapshot());
    console.log("An occupied remotes path left the drive accessible for recovery.");
}

function checkMedia() {
    see(/OTA state menu/);
    const blank = snapshot();
    assert.ok(drive(blank).every((b) => b === 0xff));
    interruptFirstHandset();
    selectDrive();
    const template = JSON.parse(board.serial.match(/^OTA doc display\.template\.jsonc ro (.+)$/m)[1]);
    const prepared = snapshot();
    checkOutsideDrive(blank, prepared);
    assert.ok(drive(prepared).includes(template));
    assert.doesNotMatch(board.serial, /handset files incomplete/);
    console.log("The first handset finished staging on reconnect after power loss.");

    checkMissingPartition(blank);
    checkPartiallyErased(blank);
    checkFolderConflict(prepared);
    const damaged = Buffer.from(prepared);
    // Locate the FAT boot sector without assuming the wear leveller's current position.
    const sector = drive(damaged).indexOf("FAT     ") - 54; // FAT12 type field
    assert.ok(sector >= 0 && sector % 4096 === 0);
    drive(damaged).fill(0, sector, sector + 512);
    boot(damaged);
    const before = snapshot();
    // Go past the SDK's eight wear-levelling handles without a reboot.
    for (let attempt = 0; attempt < 10; ++attempt) {
        refused();
        assert.match(board.serial, /f_mount failed/);
        assert.doesNotMatch(board.serial, /MAX_WL_HANDLES|partition isn't registered/);
        wait(180);
        tap(233, 337);
    }
    see(/OTA state menu/);
    const after = snapshot();
    checkOutsideDrive(before, after);
    // The wear leveller can move sectors on close, so compare file contents.
    assert.ok(drive(after).includes(template));
    console.log("Ten failed FAT mounts left the USB files in place and released their handles.");

    boot(prepared);
    selectDrive();
    assert.ok(board.serial.includes(JSON.stringify(template)));
    console.log("An intact drive reopened after a power cycle.");
}

function checkHandsets() {
    const ready = snapshot();
    const expected = {};
    const signature = (bytes, mode = "rw") => mode + " " + bytes.length + " " + crc32(bytes);
    for (const folder of readdirSync(profiles, { withFileTypes: true })) {
        if (!folder.isDirectory()) continue;
        for (const name of ["profile.jsonc", "face.svg"]) {
            const data = readFileSync(resolve(profiles, folder.name, name));
            const key = folder.name + "/" + name;
            expected[key] = signature(data);
        }
    }
    assert.deepEqual(readHandsets(), expected);
    console.log("The drive matches all " + Object.keys(expected).length + " editable handset files.");

    // A host can copy a read-only file and disappear without ejecting.
    command("edit-handsets");
    see(/OTA host edited handsets/);
    wait(100);
    const edited = readHandsets();
    assert.equal(edited["shield-2019/face.svg"], signature("edited drawing", "ro"));
    board.powerCycle();
    selectDrive();
    delete expected["denon-rc1262/face.svg"];
    expected["shield-2019/profile.jsonc"] = signature("edited map");
    expected["shield-2019/face.svg"] = signature("edited drawing");
    expected["private/profile.jsonc"] = signature("private map");
    expected["private/face.svg"] = signature("private drawing");
    assert.deepEqual(readHandsets(), expected);
    checkOutsideDrive(ready, snapshot());
    console.log("Reboot preserved edits, an incomplete pair and a private folder.");
}

function refusePartial(ready) {
    command("eject");
    see(/OTA error Incomplete file/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state review|OTA state installing/);
    checkOutsideDrive(ready, snapshot());
    wait(180);
    tap(233, 337);
    selectDrive();
}

function checkTransfers() {
    const ready = snapshot();
    // A truncated copy can still have the complete release record.
    // Even an exact sector boundary must not make it to the Install button.
    sendFile(chip, candidate.subarray(0, 8192));
    see(/OTA state copied/);
    refusePartial(ready);
    // Explorer can overwrite a file in place and leave a complete trailer
    // from the previous build, including its valid signature block CRC.
    const previous = readFileSync(resolve(dirname(inputs[1]), "trial-1.0.0.bin"));
    const mixed = Buffer.from(candidate);
    previous.subarray(-4096).copy(mixed, mixed.length - 4096);
    assert.notDeepEqual(mixed.subarray(-4096), candidate.subarray(-4096));
    sendFile(chip, mixed);
    see(/OTA state copied/);
    refusePartial(ready);
    console.log("A full-length overwrite with a stale signature sector stopped before review.");

    sendFile(chip, candidate, "full");
    see(/OTA error Drive full/);
    assert.doesNotMatch(board.serial, /OTA state copied|OTA offer|OTA state installing/);
    checkOutsideDrive(ready, snapshot());
    wait(180);
    tap(233, 337);
    selectDrive();
    console.log("A full drive stopped the copy. The host released the space for a retry.");

    sendFile(chip, candidate);
    see(/OTA progress [1-6]\d\b/);
    command("unplug");
    see(/OTA error Transfer cancelled/);
    assert.doesNotMatch(board.serial, /OTA state copied|OTA offer|OTA state installing/);
    checkOutsideDrive(ready, snapshot());
    board.powerCycle();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
    selectDrive();
    assert.doesNotMatch(board.serial, /OTA offer/);
    // Eject with no new copy. The incomplete file is still on the volume.
    refusePartial(ready);

    sendFile(chip, candidate);
    see(/OTA state copied/);
    assert.doesNotMatch(board.serial, /OTA offer/);
    const digest = createHash("sha256").update(candidate).digest("hex");
    function reviewCopy() {
        command("eject");
        see(/OTA state review/);
        see(/OTA monitor .+\r?\n/);
        assert.ok(board.serial.includes(digest), "Review did not match the full copy");
        assert.doesNotMatch(board.serial, /OTA state installing/);
        checkOutsideDrive(ready, snapshot());
        wait(180);
    }
    reviewCopy();
    tap(310, 342);
    see(/OTA cancelled/);
    see(/OTA state menu/);
    checkOutsideDrive(ready, snapshot());

    // The complete image remains after cancellation. Restarting or sharing
    // the drive cannot replace a fresh eject and local decision.
    board.powerCycle();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
    selectDrive();
    assert.doesNotMatch(board.serial, /OTA offer/);
    reviewCopy();
    board.allowRestart = true;
    tap(233, 401);
    see(/OTA confirmed ota_1/);
    const build = candidate.subarray(176, 182).toString("hex");
    assert.ok(board.serial.includes(" " + build + " ota_1 pending=1"));

    // Ejecting the unchanged file a third time must not reinstall it.
    see(/OTA state menu/);
    const installed = snapshot();
    selectDrive();
    command("eject");
    see(/OTA error Already installed/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
    checkOutsideDrive(installed, snapshot());
    console.log("Partial copies stayed inactive. A fresh review installed the retained file only once.");
}

try {
    checkMedia();
    checkHandsets();
    checkTransfers();
} finally {
    chip.free();
}

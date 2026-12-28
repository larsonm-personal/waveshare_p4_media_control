// Match hardware/partitions.csv, checked by the release tests.
const slotBytes = 6 * 1024 * 1024;
const driveOffset = 0x20000 + 2 * slotBytes;
export const flashLayout = {
    slotBytes,
    second: 0x20000 + slotBytes,
    drive: driveOffset,
    remotes: driveOffset + 10 * 1024 * 1024,
};

// Leave OTA selection untouched. Only the P4 bootloader decides whether
// the other slot can run. Stop a failed boot before it loops indefinitely.
export function breakBoot(board, slot = "both") {
    const flash = board.chip.flash_state();
    const starts = { ota_0: 0x20000, ota_1: flashLayout.second };
    for (const [name, start] of Object.entries(starts))
        if (slot === "both" || slot === name) flash.fill(0xff, start, start + 4096);
    board.chip.load_firmware(flash);
    board.powerCycle();
    for (let n = 0; n < 200; ++n) {
        board.advance(25);
        if (board.serial.includes("No bootable app partitions")) return false;
        if (/^OTA boot /m.test(board.serial)) return true;
    }
    throw Error("No boot decision from the P4");
}

// Model sector erase and write for each file in flash_args. Copying a whole
// merged image here would silently erase NVS between the table and otadata.
export function restoreSerial(board, image, plan) {
    const flash = board.chip.flash_state();
    for (const [start, end] of plan) {
        flash.fill(0xff, start, Math.ceil(end / 4096) * 4096);
        flash.set(image.subarray(start, end), start);
    }
    board.chip.load_firmware(flash);
    board.powerCycle();
}

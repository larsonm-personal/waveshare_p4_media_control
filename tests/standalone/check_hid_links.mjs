// No controller or network. The SDK check owns the synthetic links.
import assert from "node:assert/strict";
import { openPuck } from "../../desktop/firmware/emulator/open.mjs";

const [folder, image, stack] = process.argv.slice(2);
const expected = {
    bluedroid: "Bluedroid HID offline check passed",
    nimble: "HID offline check passed",
};
assert.ok(Object.hasOwn(expected, stack), "Choose bluedroid or nimble.");
const { board } = await openPuck(folder, image);
const finished = "Returned from app_main()";
for (let i = 0; i < 200 && !board.serial.includes(finished); ++i) {
    board.advance(50);
    if (/Guru Meditation|panic'ed|abort\(\) was called|panicked at/.test(board.serial)) break;
}
console.log(board.serial.slice(-1200));
if (stack === "bluedroid") {
    assert.ok(board.serial.includes("Board Bluetooth callbacks passed"));
    assert.ok(board.serial.includes("Bluedroid subscription and congestion checks passed"));
}
assert.ok(board.serial.includes(expected[stack]), "No successful HID result.");
assert.ok(board.serial.includes(finished), "The probe did not return cleanly.");

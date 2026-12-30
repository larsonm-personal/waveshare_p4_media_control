// Boot a standalone consumer with temporary flash. No network bridge.
import assert from "node:assert/strict";
import { openPuck } from "../../desktop/firmware/emulator/open.mjs";

const [emu, flash, expected] = process.argv.slice(2);
assert.ok(expected);
const { board } = await openPuck(emu, flash);
for (let i = 0; i < 200 && !board.serial.includes(expected); ++i) board.advance(50);
console.log(board.serial.slice(-650));
assert.ok(board.serial.includes(expected), "Missing " + expected);
assert.doesNotMatch(board.serial, /Guru Meditation|abort\(\) was called|panicked at/);

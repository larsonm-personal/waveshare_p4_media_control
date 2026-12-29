// Only the already-linked independent binary is passed to the emulator.
import assert from "node:assert/strict";
import { openPuck } from "../../desktop/firmware/emulator/open.mjs";
const { board } = await openPuck(...process.argv.slice(2, 4));
for (let i = 0; i < 120 && !board.serial.includes("Kiosk clients"); ++i) board.advance(50);
console.log(board.serial.slice(-400));
assert.match(board.serial, /Kiosk clients passed/);

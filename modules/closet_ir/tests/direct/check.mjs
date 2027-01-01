// The probe uses lwIP loopback only. No host proxy or credentials.
import assert from "node:assert/strict";
import { openPuck } from "../../../../desktop/firmware/emulator/open.mjs";
const [folder, image, mode = "loopback"] = process.argv.slice(2);
assert.ok(["loopback", "baseline", "client"].includes(mode));
const { board } = await openPuck(folder, image);
const finished = "Returned from app_main()";
for (let i = 0; i < 600 && !board.serial.includes(finished); ++i) {
    board.advance(50);
    if (/Guru Meditation|panic'ed|abort\(\) was called|panicked at|assert failed/.test(board.serial)) break;
}
console.log(board.serial.slice(-1750));
assert.ok(board.serial.includes("IR direct check passed"));
assert.ok(board.serial.includes(finished));
assert.equal(board.serial.includes("IR memory client"), mode !== "baseline");
if (mode === "loopback") {
    assert.ok(board.serial.includes("IR guarded retry checks passed"));
    assert.ok(board.serial.includes("IR verified 9 exchanges"));
    assert.equal(board.serial.match(/result Submitted/g)?.length, 1);
    assert.ok(board.serial.includes("IR Ready result Submitted"));
}
if (mode === "client") assert.ok(board.serial.includes("IR local result Unavailable"));

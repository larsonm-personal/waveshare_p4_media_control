// The probe uses lwIP loopback only. No host proxy or credentials.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import assert from "node:assert/strict";
import { openPuck } from "../../../../desktop/firmware/emulator/open.mjs";
const [folder, image, mode = "loopback", pack] = process.argv.slice(2);
assert.ok(["loopback", "baseline", "client", "receive", "matching"].includes(mode));
function prepare(firmware) {
    if (mode !== "matching") return firmware;
    const index = readFileSync(join(pack, "index.bin"));
    const samples = readFileSync(join(pack, "probe.bin"));
    assert.equal(samples.length, 728);
    const offset = 0x180000;
    assert.ok(firmware.length <= offset && offset + 4 + samples.length + index.length <= 0x400000);
    const flash = Buffer.alloc(offset + 4 + samples.length + index.length, 0xff);
    firmware.copy(flash);
    flash.writeUInt32LE(index.length, offset);
    samples.copy(flash, offset + 4);
    index.copy(flash, offset + 4 + samples.length);
    return flash;
}
const { board } = await openPuck(folder, image, { prepare });
const finished = "Returned from app_main()";
const keys = [];
let cancelled = false;
const press = (key) => board.chip.uart_input(new TextEncoder().encode(key));
for (let i = 0; i < 600 && !board.serial.includes(finished); ++i) {
    board.advance(50);
    if (mode === "receive") {
        const requests = [...board.serial.matchAll(/IR local ([SR]) (?:start|retry) \| C cancel/g)];
        if (!keys.length) assert.ok(!board.serial.includes("IR learn"));
        if (requests.length > keys.length) {
            const key = requests[keys.length][1];
            keys.push(key);
            press(key);
        }
        if (!cancelled && board.serial.includes("IR pending | C cancel")) {
            cancelled = true;
            press("C");
        }
    }
    if (/Guru Meditation|panic'ed|abort\(\) was called|panicked at|assert failed/.test(board.serial)) break;
}
if (mode === "receive") {
    assert.ok(
        !/AAAAAAAAAAAA|02:00:00:00:00:01|ir-test-only|timings_us|-600,|ir_replay|Submitted/.test(
            board.serial,
        ),
        "Sensitive data or transmission in receive log",
    );
    console.log(
        board.serial
            .split(/\r?\n/)
            .filter((line) => line.startsWith("IR "))
            .join("\n"),
    );
    assert.ok(board.serial.includes("IR receive checks passed"));
    assert.equal(keys.join(""), "SS" + "R".repeat(12));
    assert.ok(cancelled);
    assert.deepEqual(
        [...board.serial.matchAll(/IR learn stopped (\w+)/g)].map((m) => m[1]),
        [
            "Duplicate",
            "Repeat",
            "Restart",
            "Late",
            "Invalid",
            "Invalid",
            "Peer",
            "Timeout",
            "Cancelled",
            "Peer",
            "Network",
            "Expired",
        ],
    );
    assert.ok(board.serial.includes("press A1 within 350 ms"));
    const steps = [...board.serial.matchAll(/IR learn (\d)\/4 (?:press (\w+)|complete)/g)].map(
        (m) => m[1] + (m[2] ?? ""),
    );
    const batch = ["0A1", "1A2", "2B1", "3B2", "4"];
    assert.deepEqual(steps.slice(0, 5), batch);
    assert.deepEqual(steps.slice(-5), batch);
    assert.equal(steps.filter((step) => step === "4").length, 2);
} else {
    console.log(board.serial.slice(-1750));
}
assert.ok(board.serial.includes("IR direct check passed"));
assert.ok(board.serial.includes(finished));
assert.equal(board.serial.includes("IR memory client"), mode !== "baseline" && mode !== "matching");
if (mode === "matching") assert.match(board.serial, /IR matching profiles=\d+ bytes=\d+ us=\d+/);
if (mode === "loopback") {
    assert.ok(board.serial.includes("IR guarded retry checks passed"));
    assert.ok(board.serial.includes("IR verified 9 exchanges"));
    assert.equal(board.serial.match(/result Submitted/g)?.length, 1);
    assert.ok(board.serial.includes("IR Ready result Submitted"));
}
if (mode === "client") assert.ok(board.serial.includes("IR local result Unavailable"));

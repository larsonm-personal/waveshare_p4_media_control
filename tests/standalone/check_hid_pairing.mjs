// The live guest owns every private button. Supply only touch coordinates,
// synthetic advertisements, link callbacks and raw keyboard reports.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const room = await openRoom(folder, image);
async function touch(x, y) {
    room.board.pointer({ x, y });
    room.board.pointer(null);
    await room.advance(300);
}
async function open() {
    await touch(233, 289);
    await touch(233, 359);
    await touch(139, 287);
    await touch(233, 185);
}

// Compare the static title or row region in memory. Never save a frame
// or copy the code area into a test failure or a screenshot.
const strip = (top, height) => Buffer.from(room.board.pixels.subarray(932 * top, 932 * (top + height)));
const title = () => strip(66, 38);
// Check that the code line has bright text in place without recording it.
// Exact six-digit formatting is tested in Rust, independent of font metrics.
function codeVisible() {
    const pixels = room.board.pixels;
    let lit = 0;
    for (let y = 202; y < 236; ++y) {
        for (let x = 145; x < 321; ++x) {
            const i = 932 * y + 2 * x;
            const rgb565 = pixels[i] | (pixels[i + 1] << 8);
            if (((rgb565 >> 5) & 63) > 48) ++lit;
        }
    }
    return lit > 100;
}
async function send(...bytes) {
    room.trial([0, 66, ...bytes]);
    await room.advance(200);
}
const event = (op, link, scan, id, ...data) => send(op, link, scan, 0, 0, 0, id, ...data);
const found = (scan, id, role = 1) => event(6, 1, scan, id, role, 1, ...Buffer.from("Twin"));
const digits = 740319;
const prompt = (scan, id, style, link = 7) =>
    event(7, link, scan, id, style, digits & 255, (digits >> 8) & 255, digits >> 16);
const secured = (scan, id, role = 1, link = 7) => event(8, link, scan, id, role, 7);
const checkPrivate = (data) => {
    assert.ok(!data.includes(String(digits)), "Private code escaped");
    assert.ok(!data.includes("Twin"), "Input candidate escaped");
    assert.ok(!data.includes("Pair this input"), "Private prompt escaped");
};

try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    const current = await room.api("dial");
    await room.api("input", { page: "network", version: current.dial.version });
    await room.advance(460);
    const original = (await room.api("dial")).dial;
    await open();
    const viewer = room.browser();
    await viewer("login", { password });
    const choose = title();
    await found(1, 10);
    assert.ok(choose.equals(title()));
    await touch(233, 227);
    const scan = title();
    assert.ok(!scan.equals(choose));
    await found(1, 10);
    const first = strip(159, 48);
    await found(1, 11);
    assert.ok(first.equals(strip(159, 48)));
    assert.ok(!first.equals(strip(227, 48)));
    await touch(233, 251);
    const connecting = title();
    assert.ok(!connecting.equals(scan));
    await prompt(1, 10, 1);
    const failure = title();
    assert.ok(!failure.equals(connecting));
    await touch(316, 350);
    assert.ok(choose.equals(title()), "Wrong identity did not stop pairing");

    await touch(233, 227);
    const empty = strip(150, 190);
    await found(1, 11);
    assert.ok(empty.equals(strip(150, 190)), "Late scan changed candidates");
    await found(2, 11);
    await touch(233, 183);
    assert.ok(connecting.equals(title()));
    await prompt(2, 11, 1);
    const confirm = title();
    assert.ok(codeVisible(), "Keyboard code missing");
    const countdown = strip(113, 29);
    await room.advance(1100);
    assert.ok(!countdown.equals(strip(113, 29)), "Pairing countdown stalled");
    assert.ok(!confirm.equals(connecting) && !confirm.equals(failure));
    for (const client of [room.api, viewer]) {
        for (const name of ["state", "dial"]) {
            const view = await client(name);
            checkPrivate(JSON.stringify(view));
            assert.deepEqual(view.dial.commands, original.commands);
        }
    }
    const { dial } = await viewer("dial");
    await viewer("input", { version: dial.version, gesture: "touch 316 350 316 350" }, 409);
    assert.ok(confirm.equals(title()), "Second login changed the pairing prompt");
    await room.api("input", { version: original.version, gesture: "touch 316 350 316 350" }, 409);
    await secured(2, 11);
    assert.ok(confirm.equals(title()), "Premature security callback advanced pairing");
    await send(3, 7, 11, 2, 0, 0, 0, 0, 41, 0, 0, 0, 0, 0);
    assert.ok(confirm.equals(title()));
    await touch(316, 350);
    const waiting = title();
    assert.ok(!waiting.equals(confirm));
    await secured(2, 11);
    const verified = title();
    assert.ok(!verified.equals(waiting) && !verified.equals(failure));
    await send(4, 6);
    assert.ok(verified.equals(title()));
    await send(4, 7);
    assert.ok(failure.equals(title()), "Disconnect did not end the test");

    await touch(316, 350);
    await touch(233, 297);
    await found(3, 12, 2);
    await touch(233, 183);
    await prompt(3, 12, 0);
    assert.ok(confirm.equals(title()));
    await touch(150, 350);
    await secured(3, 12, 2);
    assert.equal((await room.api("state")).dial.page, "network");
    await open();
    assert.ok(choose.equals(title()));
    await touch(233, 297);
    await found(4, 12, 2);
    await touch(233, 183);
    await prompt(4, 12, 2);
    assert.ok(codeVisible(), "Comparison code missing");
    assert.ok(confirm.equals(title()));
    await touch(316, 350);
    await secured(4, 12, 2);
    assert.ok(verified.equals(title()), "Clicker did not reach the same link check");
    await touch(233, 350);
    assert.equal((await room.api("state")).dial.page, "network");
    checkPrivate(room.board.serial);
    for (const bytes of room.drive.values()) checkPrivate(bytes.toString());
    assert.ok(!room.board.serial.includes("HID trial edge"));
    console.log(
        "Local input pairing passed. Stale scans, wrong peers, browser input and late links blocked.",
    );
    process.exit(0);
} catch (error) {
    console.error(
        error.stack
            ?.split("\n")
            .filter((line) => line.includes("check_hid_pairing.mjs"))
            .join("\n") || "Pairing check failed",
    );
    process.exit(1);
}

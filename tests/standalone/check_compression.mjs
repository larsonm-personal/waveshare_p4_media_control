// A real guarded write through the P4 HTTP driver. Both DTS codecs support Low.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
const [folder, image] = process.argv.slice(2);
const { state, target } = await receiver();
const host = "192.0.2.10";
state.codec = "DTS";
const home = JSON.parse(readFileSync(new URL("../../src/defaults/pages/home.json", import.meta.url)));
home.right = { device: "denon", action: "compression", value: "low" };
home.left = { device: "denon", action: "compression", value: "high" };
const drive = new Map([["pages/home.jsonc", Buffer.from(JSON.stringify(home))]]);
const s = await openRoom(folder, image, {
    drive,
    route: (address, port) => (address === host && port === 8080 ? target : null),
});
const log = (line) => s.until(() => s.board.serial.includes(line), line, 6500);
async function press(x) {
    const { dial } = await s.api("state");
    assert.equal(dial.page, "home");
    await s.api("input", { version: dial.version, gesture: `touch ${x} 233 ${x} 233` });
}
try {
    await log("Webmin ready");
    await s.api("login", { password });
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    await s.operation("denon", { host, model: "AVR-X3900H" });
    await s.until(() => state.diagnostics > 0, "signal");
    await s.advance(350);
    const { dial } = await s.api("state");
    await s.api("input", { page: "home", version: dial.version });
    state.dropReply = true;
    await press(401);
    await log("Denon compression Low confirmed");
    assert.match(s.board.serial, /Sent Denon compression Low via Denon HTTP. Reply lost/);
    await s.advance(4200);
    assert.equal(state.writes.length, 1);
    assert.ok(state.writes[0].endsWith("PSDRC%20LOW"));
    state.dropReply = false;
    await press(401);
    await log("Denon compression Low already set");
    state.hold = true;
    await press(60);
    await s.until(() => state.resume, "stalled guard");
    state.codec = "DTS-HD MA";
    state.hold = false;
    state.resume();
    await log("Denon compression High cancelled.");
    await s.advance(4250);
    assert.equal(state.writes.length, 1);
    // A second remote changes only DRC. The input, listening mode and
    // codec remain unchanged. The stale High request must still stop.
    const start = s.board.serial.length;
    state.hold = true;
    delete state.resume;
    await press(60);
    await s.until(() => state.resume, "second guard");
    state.compression = 0;
    state.hold = false;
    state.resume();
    await s.until(
        () =>
            state.writes.length > 1 ||
            s.board.serial.slice(start).includes("Denon compression High cancelled."),
        "manual override",
    );
    await s.advance(4200);
    assert.equal(state.writes.length, 1, "Must respect a new setting on the same codec");
    assert.equal(state.compression, 0);
    await press(60);
    await log("Denon compression High confirmed");
    assert.equal(state.writes.length, 2);
    assert.ok(state.writes.at(-1).endsWith("PSDRC%20HI"));
    console.log("A same-codec remote change cancelled the old tap. One new tap applied High.");
    console.log(
        "A lost compression reply reconciled once. A codec change during preflight blocked a supported level.",
    );
    // The first codec still agrees with the dial, but a second one
    // contradicts it during the fresh check for this press.
    const before = s.board.serial.length;
    state.hold = true;
    delete state.resume;
    await press(401);
    await s.until(() => state.resume, "codec guard");
    state.extraCodec = "PCM";
    state.hold = false;
    state.resume();
    await s.until(
        () =>
            state.writes.length > 2 ||
            s.board.serial.slice(before).includes("Denon compression Low cancelled."),
        "conflicting codecs",
    );
    assert.equal(state.writes.length, 2, "Two reported codecs cannot authorize compression");
    async function refresh() {
        const previous = state.diagnostics;
        await s.api("refresh", {});
        await s.until(() => state.diagnostics > previous, "fresh signal");
        await s.advance(350);
        return (await s.api("state")).readings.denon;
    }
    const conflict = await refresh();
    assert.equal(conflict.sound, "Stereo");
    assert.equal(conflict.signal.codec, "");
    assert.equal(conflict.signal.rate, "48 kHz");
    assert.equal(conflict.signal.hdr_in, "HDR10");
    assert.equal(conflict.compression_limit, "No data");
    delete state.extraCodec;
    assert.equal((await refresh()).signal.codec, "DTS-HD MA");
    assert.equal(state.writes.length, 2);
    console.log("Conflicting codecs blocked compression. The next clean poll recovered without a write.");
    process.exit(0);
} catch (error) {
    console.error(error, s.board.serial.slice(-1400), state.writes);
    process.exit(1);
}

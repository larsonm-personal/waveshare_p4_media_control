// Verify the live firmware under delayed, missing and stale equipment responses.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { player } from "./heos.mjs";

const [folder, image] = process.argv.slice(2);
const { state, target } = await receiver();
const host = "192.0.2.10";
const heos = await player(host);
const s = await openRoom(folder, image, {
    route: (address, port) => (address === host ? { 8080: target, 1255: heos.target }[port] : undefined),
});
const { board } = s;
const levels = () => state.writes.map((path) => Number(path.split("+").at(-1)));
const log = (text) => s.until(() => board.serial.includes(text), text, 6000);
async function holdGuard() {
    state.hold = true;
    state.resume = null;
    board.turn(-1);
    await s.until(() => state.resume, "hold receiver response", 3000);
}
function release() {
    state.hold = false;
    state.resume();
}
async function overlap() {
    await holdGuard();
    board.turn(-1);
    await s.advance(230);
    release();
}
async function reading(matches) {
    for (let i = 0; i < 24; ++i) {
        const d = (await s.api("state")).readings.denon;
        if (matches(d)) return;
        await s.advance(300);
    }
    throw Error("Expected a fresh receiver reading.");
}
try {
    await log("Webmin ready");
    await s.api("login", { password });
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    const info = await s.operation("denon", { host, model: "AVR-X3900H" });
    await s.api("volume-limit", { previous: info.volumeLimit, db: -40 });
    await reading((d) => d?.db === -45);
    state.dropReply = true;
    await overlap();
    await log("Denon reply lost");
    await reading((d) => d?.db === -45.5);
    await s.advance(420);
    assert.deepEqual(levels(), [-45.5]);
    state.dropReply = false;
    state.offline = true;
    await s.api("refresh", {});
    await reading((d) => d?.error);
    board.turn(-1);
    await log("Check Denon input");
    state.offline = false;
    state.truncate = true;
    await s.api("refresh", {});
    await s.until(() => state.shortReads > 0, "short identity");
    await s.advance(700);
    assert.ok((await s.api("state")).readings.denon.error);
    state.truncate = false;
    state.db = -47;
    await s.api("refresh", {});
    await reading((d) => d?.db === -47);
    assert.deepEqual(levels(), [-45.5]);
    console.log("No replay after a lost reply, offline turn, truncated response or reconnect.");
    await overlap();
    await log("Denon confirmed -48");
    assert.deepEqual(levels(), [-45.5, -47.5, -48]);
    console.log("The second turn waited for a fresh readback.");
    await s.advance(300);
    // The local press cue can change pixels while the release is still
    // queued. Require a change away from the cue and a consumed release.
    const stride = 466 * 2;
    const middle = () => board.pixels.subarray(233 * stride, 234 * stride);
    const home = Buffer.from(middle());
    await holdGuard();
    board.pointer({ x: 233, y: 411 });
    board.pointer(null);
    await s.until(
        () => !board.queue.length && !board.touch.unread && !home.equals(middle()),
        "page change while HTTP pending",
        750,
    );
    assert.equal((await s.api("dial")).dial.page, "scenes");
    state.db = -49;
    release();
    await log("Denon changed or unavailable");
    assert.deepEqual(levels(), [-45.5, -47.5, -48]);
    assert.equal((await s.api("state")).dial.page, "scenes");
    console.log("Touch worked while a guarded request waited. A stale level blocked the write.");
    const record = (action) => s.api("denon-recording", { action });
    const viewer = s.browser();
    await viewer("login", { password });
    await record("start-heos");
    assert.deepEqual((await viewer("state")).denonRecording, { phase: "busy" });
    for (const action of ["start", "finish", "discard", "download"])
        await viewer("denon-recording", { action }, 409);
    let observed;
    for (let i = 0; i < 15; ++i) {
        observed = (await s.api("state")).denonRecording.heos?.last;
        if (observed?.position_ms === 500) break;
        await s.advance(180);
    }
    assert.equal(observed?.position_ms, 500);
    assert.equal(observed?.state, "PAUSED");
    assert.equal((await record("finish")).phase, "ready");
    await viewer("denon-recording", { action: "download" }, 409);
    const { text } = await record("download");
    assert.ok(!text.includes("private-title") && !text.includes(host));
    const rows = text
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line));
    assert.equal(rows[0].zone.db, -49);
    assert.equal(rows.flatMap((row) => row.heos).at(-1).source_id, 17);
    await record("discard");
    await record("start");
    await s.api("logout", {});
    await s.advance(1100);
    await s.api("login", { password });
    assert.equal((await s.api("state")).denonRecording, undefined, "Recording outlived its session");
    assert.deepEqual(levels(), [-45.5, -47.5, -48]);
    console.log("Exported a receiver timeline with read-only HEOS data, excluding track titles.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-1200), state.writes);
    process.exit(1);
}

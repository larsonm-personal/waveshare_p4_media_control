// Verify the live firmware under delayed, missing and stale equipment responses.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { captureActions } from "./capture.mjs";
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
async function overlap(close = false) {
    await holdGuard();
    if (close) state.afterClose = () => {};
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
    await reading((d) => d?.db === -45 && d.signal?.compression === "Medium");
    const original = await s.api("denon-audio", {});
    assert.ok(original.signal_ms > 0);
    assert.equal(original.settings.sound.value, "Stereo");
    // Change the fixture as if by remote. A second click must not advance
    // the comparison until the receiver worker publishes new diagnostics.
    state.compression = 0;
    state.mode = ""; // The receiver omits its listening mode during the change.
    const after = { after_ms: original.signal_ms };
    const waiting = await s.api("denon-audio", after, 409);
    assert.match(waiting.error, /fresh Denon audio/);
    await reading((d) => d?.signal?.compression === "Off");
    const changed = await s.api("denon-audio", after);
    assert.ok(changed.signal_ms > original.signal_ms);
    assert.equal(changed.settings.compression.value, "Off");
    assert.deepEqual(changed.settings.sound, { issue: "Not reported" });
    assert.equal(changed.codec, original.codec);
    state.mode = "Stereo";
    state.compression = 2;
    await reading((d) => d?.signal?.compression === "Medium");
    const restored = await s.api("denon-audio", { after_ms: changed.signal_ms });
    assert.ok(restored.signal_ms > changed.signal_ms);
    assert.equal(restored.settings.sound.value, "Stereo");
    assert.equal(restored.settings.compression.value, original.settings.compression.value);
    assert.deepEqual(state.writes, []);
    console.log("Three distinct Denon diagnostics, no writes and no duplicate comparison step.");
    // A second turn still has time left when the first operation times out.
    // Expiring the first operation must discard both, even on a fresh poll.
    await holdGuard();
    await s.advance(550);
    board.turn(-1);
    await s.advance(160);
    const deferred = (await s.api("dial")).dial.feedback;
    assert.equal(deferred.text, "Waiting for Denon");
    await log("Denon confirmation timed out");
    release();
    await s.advance(1500);
    assert.deepEqual(state.writes, [], "Deferred turn survived its predecessor's timeout");
    const expired = (await s.api("dial")).dial.feedback;
    assert.equal(expired.id, deferred.id);
    assert.equal(expired.state, "uncertain");
    console.log("A late guard cancelled the pending and deferred turns before receiver recovery.");
    // A close-only receiver also needs a connection for the command itself.
    // Let only this last handshake complete after the operation expires.
    await holdGuard();
    let gate;
    state.afterClose = () => {
        gate = s.holdConnect(8080);
    };
    const offset = board.serial.length;
    release();
    await s.until(() => gate?.held(), "hold final volume connection");
    await s.until(() => board.serial.slice(offset).includes("Denon confirmation timed out"), "turn expiry");
    const reads = state.reads;
    gate.release();
    // The cancelled socket's readback may be on a new connection. Wait
    // for that read before holding the guard of an independent turn.
    await s.until(() => state.reads > reads, "read after late connection", 5000);
    await s.advance(380);
    assert.deepEqual(state.writes, [], "Expired volume was sent after reconnect");
    console.log("No volume command after the final connection outlived a turn.");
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
    const reopened = state.identifications;
    await overlap(true);
    await log("Denon confirmed -48");
    assert.ok(state.identifications >= reopened + 2, "Expected a close-only preflight");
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
    const record = captureActions(s);
    const viewer = s.browser();
    await viewer("login", { password });
    const first = await record("start-heos");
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
    // The last HEOS state and even a freshly sampled HDMI diagnosis
    // cannot establish what the Bluetooth phone is playing.
    state.input = "BT";
    await s.api("refresh", {});
    await reading((d) => d?.input === "BT" && d.signal?.hdmi_in === "2160p");
    const phone = (await s.api("state")).dial.nowPlaying;
    assert.equal(phone.player, "Phone");
    assert.match(phone.audio, /PCM/);
    for (const key of ["video", "app", "state", "elapsed", "duration", "codecs"])
        assert.equal(phone[key], undefined, key);
    assert.deepEqual(phone.keys, []);
    state.input = "BD";
    await s.api("refresh", {});
    await reading((d) => d?.input === "BD" && d.signal?.hdmi_in === "2160p");
    assert.equal((await s.api("state")).dial.nowPlaying.video, "2160p HDR10");
    assert.equal((await record("finish")).phase, "ready");
    await viewer("denon-recording", { action: "download" }, 409);
    const { text } = await record("download");
    assert.ok(!text.includes("private-title") && !text.includes(host));
    const rows = text
        .trim()
        .split("\n")
        .map((line) => JSON.parse(line));
    assert.equal(rows[0].zone.db, -49);
    // The recorder masks native input codes, but preserves the raw diagnostics.
    const switched = rows.findIndex((row) => row.zone?.on && row.zone.input !== rows[0].zone.input);
    assert.ok(switched > 0);
    assert.match(rows[switched].zone.input, /^Input \d+$/);
    assert.equal(rows[switched].signal?.hdmi_in, "2160p");
    const earlier = rows.slice(0, switched).flatMap((row) => row.heos ?? []);
    assert.equal(earlier.at(-1)?.source_id, 17, "Switching inputs lost the last HEOS observation");
    assert.equal(earlier.at(-1).position_ms, 500);
    assert.deepEqual(
        rows.slice(switched).flatMap((row) => row.heos ?? []),
        [],
    );
    await record("discard");
    const replacement = await record("start");
    assert.notEqual(first.id, replacement.id);
    // Two tabs can share one login. Hold the first tab's actions until
    // a new recording exists. They must not finish or delete it.
    for (const action of ["finish", "discard", "download"]) {
        await s.api("denon-recording", { action, id: first.id }, 409);
        await s.api("denon-recording", { action }, 409);
    }
    const active = (await s.api("state")).denonRecording;
    assert.equal(active.id, replacement.id);
    assert.ok(["waiting", "recording"].includes(active.phase));
    await record("finish");
    await s.api("denon-recording", { action: "download", id: first.id }, 409);
    assert.equal((await s.api("state")).denonRecording.id, replacement.id);
    console.log("A stale tab could not finish, download or discard a replacement recording.");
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

// Same clean P4 image, HTTPS enrollment and loopback receiver on both sides of a change.
// Guest time and local peer wall time are separate. No host service controls the puck.
import assert from "node:assert/strict";
import { performance } from "node:perf_hooks";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { begin } from "../migration/device.mjs";

const [folder, image] = process.argv.slice(2);
const { state, target } = await receiver();
const host = "192.0.2.10";
state.db = -40;
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? target : undefined),
});
const { chip, board } = room;
const guest = () => chip.emulated_us();
const results = [];
async function turn(steps, lose = false) {
    const trial = await begin(room, lose ? "denon-lost" : "denon", 8080);
    const target = state.db + steps / 2;
    const previous = state.writes.length;
    const expected = lose ? "Denon reply lost" : `Denon confirmed ` + target;
    const start = board.serial.length;
    const before = Buffer.from(board.pixels);
    const at = guest();
    const wall = performance.now();
    const trace = { steps, lose };
    state.dropReply = lose;
    state.trace = (phase, path) => {
        const write = path.includes("AppVolume.xml?");
        if (write) trial?.seen(phase);
        if (write && phase === "headers") {
            trace.headers = guest() - at;
            trace.peerMs = performance.now() - wall;
        }
        if (write && phase === "body") {
            trace.body = guest() - at;
            trace.gapMs = performance.now() - wall - trace.peerMs;
        }
        if (write && (phase === "drop" || phase === "ack")) trace[phase] = guest() - at;
        if (phase === "body" && path.endsWith("AppCommand.xml")) {
            const request = trace.body === undefined ? "guard" : "readback";
            trial?.seen(request);
            trace[request] ??= guest() - at;
        }
    };
    board.turn(steps);
    await room.until(
        () => {
            if (trace.pixels === undefined && board.pixels.some((value, i) => value !== before[i]))
                trace.pixels = guest() - at;
            if (board.serial.slice(start).includes(expected)) trace.result ??= guest() - at;
            return trace.result !== undefined && trace.pixels !== undefined;
        },
        expected,
        6500,
    );
    await room.advance(200);
    state.trace = null;
    const receipt = (await room.api("dial")).dial.feedback;
    assert.equal(receipt.state, lose ? "uncertain" : "confirmed");
    assert.equal(receipt.text, lose ? "Check level first" : "Level confirmed");
    assert.equal(state.writes.length, previous + 1);
    assert.equal(state.db, target);
    assert.ok(trace.guard <= trace.headers && trace.headers <= trace.body);
    assert.ok(trace.body <= trace[lose ? "drop" : "ack"] && trace.body <= trace.readback);
    if (lose) assert.ok(!board.serial.slice(start).includes("Denon confirmed"));
    await trial?.finish(state.writes.length - previous);
    results.push(trace);
    console.log("level", JSON.stringify(trace));
}

try {
    await room.until(() => board.serial.includes("Webmin ready"), "start");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host, model: "AVR-X3900H" });
    const setup = await room.api("volume-limit", { previous: info.volumeLimit, db: -30 });
    assert.equal(setup.dial.page, "home", "first turn after setup must control volume");
    for (let i = 0; i < 15; ++i) {
        if ((await room.api("state")).readings.denon?.db === -40) break;
        await room.advance(150);
    }
    await room.advance(300);
    for (let i = 0; i < 4; ++i) {
        await turn(-1);
        await turn(1);
    }
    await turn(-1, true);
    await room.advance(2500);
    assert.equal((await room.api("state")).readings.denon.db, -40.5);
    assert.equal(state.writes.length, 9);
    // Withdraw an approved level change while its blocking preflight read
    // is still at the peer. The receiver must check cancellation again.
    const previous = (await room.api("state")).volumeLimit;
    assert.equal(previous.db, -30);
    state.dropReply = false;
    const pending = await begin(room, "denon-withdrawn", 8080);
    state.hold = true;
    state.resume = null;
    board.turn(-1);
    await room.until(() => state.resume, "pending preflight");
    pending?.seen("guard");
    const waiting = (await room.api("dial")).dial;
    assert.equal(waiting.feedback.state, "pending");
    // A menu remains available during a blocked preflight.
    const settings = await room.api("input", { version: waiting.version, page: "settings" });
    assert.equal(settings.dial.page, "settings");
    assert.equal(settings.receipt, undefined);
    assert.equal(settings.dial.feedback.id, waiting.feedback.id);
    await room.api("input", { version: settings.inputVersion, page: "home" });
    const changed = await room.api("volume-limit", { previous, db: -31 });
    assert.equal(changed.volumeLimit.db, -31);
    state.hold = false;
    state.resume();
    await room.advance(1500);
    assert.equal(state.writes.length, 9, "Revoked operation escaped its preflight");
    assert.equal(state.db, -40.5);
    await pending?.finish(0);
    console.log("Changing the limit cancelled the pending turn without a write.");
    // The connected AVR must not make RC-1262 zone selection, power,
    // the sleep timer or Quick Select available as direct commands.
    for (const [x, y] of [
        [183, 129],
        [378, 129],
        [370, 1531],
        [82, 1696],
    ]) {
        const view = (await room.api("state")).dial;
        const tap = await room.api("input", {
            version: view.version,
            handset: "receiver",
            revision: view.handsets.revision,
            x,
            y,
        });
        assert.equal(tap.dial.feedback.text, "Key disabled");
    }
    assert.equal(state.writes.length, 9);
    // The receiver artwork uses the same volume and mute policy as the physical ring.
    for (const [x, result] of [
        [370, "confirmed -41.0 dB, mute off"],
        [237, "confirmed -41.0 dB, mute on"],
    ]) {
        const view = (await room.api("state")).dial;
        const start = board.serial.length;
        const count = state.writes.length;
        const accepted = await room.api("input", {
            version: view.version,
            handset: "receiver",
            revision: view.handsets.revision,
            x,
            y: 891,
        });
        assert.equal(accepted.dial.feedback.state, "pending");
        assert.equal(accepted.dial.feedback.id, accepted.receipt);
        await room.until(() => board.serial.slice(start).includes(result), result);
        const final = (await room.api("dial")).dial.feedback;
        assert.equal(final.id, accepted.receipt);
        assert.equal(final.state, "confirmed");
        await room.advance(120);
        assert.equal(state.writes.length, count + 1);
    }
    assert.equal(state.db, -41);
    assert.equal(state.mute, true);
    assert.deepEqual(state.writes.slice(9), [
        "/goform/formiPhoneAppVolume.xml?1+-41.0",
        "/goform/formiPhoneAppMute.xml?1+MuteOn",
    ]);
    console.log("RC-1262 sent only a main-zone half-step down and mute.");
    // A successful quick zone poll must not keep stale diagnostics actionable.
    await room.advance(2300);
    assert.ok((await room.api("state")).readings.denon.signal);
    state.skipSignal = true;
    const zoneReads = state.reads;
    await room.advance(5400);
    const zone = (await room.api("state")).readings.denon;
    assert.ok(state.reads > zoneReads);
    assert.equal(zone.db, -41);
    assert.equal(zone.signal, undefined);
    state.skipSignal = false;
    await room.api("refresh", {});
    await room.advance(2500);
    assert.ok((await room.api("state")).readings.denon.signal);
    assert.equal(state.writes.length, 11);
    // Both taps see the same unmuted reading. Hold the main-zone
    // check until the second physical touch has reached the puck.
    const tapMute = () => {
        board.pointer({ x: 233, y: 55 });
        board.pointer(null);
    };
    state.mute = false;
    await room.api("refresh", {});
    await room.advance(450);
    assert.equal((await room.api("state")).readings.denon.muted, false);
    const first = state.writes.length;
    state.hold = true;
    state.resume = null;
    tapMute();
    await room.until(() => state.resume, "mute guard");
    await room.advance(140);
    const pendingMute = (await room.api("dial")).dial.feedback;
    assert.equal(pendingMute.state, "pending");
    tapMute();
    await room.advance(180);
    const second = (await room.api("dial")).dial.feedback;
    state.hold = false;
    state.resume();
    await room.advance(1500);
    assert.deepEqual(state.writes.slice(first), ["/goform/formiPhoneAppMute.xml?1+MuteOn"]);
    assert.equal(state.mute, true);
    assert.notEqual(second.id, pendingMute.id);
    assert.equal(second.state, "blocked");
    assert.equal(second.text, "Wait for receiver");
    assert.equal((await room.api("state")).readings.denon.muted, true);
    tapMute();
    await room.until(() => !state.mute, "fresh unmute");
    await room.advance(250);
    assert.deepEqual(state.writes.slice(first + 1), ["/goform/formiPhoneAppMute.xml?1+MuteOff"]);
    console.log("A second tap during mute could not unmute. A fresh tap after confirmation worked.");
    const metrics = {};
    for (const key of ["guard", "headers", "body", "gapMs", "readback", "result", "pixels"]) {
        const values = results
            .filter((t) => !t.lose)
            .map((t) => t[key])
            .sort((a, b) => a - b);
        metrics[key] = { median: (values[3] + values[4]) / 2, p95: values.at(-1) };
    }
    console.log("Confirmed turns, guest us and host gapMs", JSON.stringify(metrics));
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-1200), state.writes);
    process.exit(1);
}

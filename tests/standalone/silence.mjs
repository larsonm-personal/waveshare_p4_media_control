// Keep the addresses, station and sockets. A peer that accepts requests
// but stops answering is a different failure from a connection close.
import assert from "node:assert/strict";
import { captureActions } from "./receiver.mjs";
import { inspect } from "./outage.mjs";

async function unansweredReads(room, { denon, ha, heos }) {
    const record = captureActions(room);
    const progress = (v) => v.denonRecording?.heos?.last?.position_ms;
    const outlet = (v) => v.readings.home_assistant?.sub_a?.state;
    await record("start-heos");
    await inspect(room, "HEOS before silence", (v) => progress(v) === 500);
    const zone = denon.state.reads;
    const fault = { id: "switch.first", count: 0, silent: true };
    denon.state.silent = true;
    ha.control.failedRead = fault;
    await room.until(
        () => denon.state.reads > zone && fault.count > 0,
        "unanswered zone and switch reads",
        12000,
    );
    await room.advance(16000);
    const quiet = await room.api("state");
    console.log("Unanswered reads", {
        zone: denon.state.reads - zone,
        switch: fault.count,
        receiver: quiet.readings.denon?.error,
        outlet: outlet(quiet),
        heos: quiet.denonRecording?.heos?.last,
    });
    assert.ok(quiet.readings.denon?.error || quiet.readings.denon?.stale);
    assert.ok([undefined, "unavailable"].includes(outlet(quiet)));
    assert.equal(quiet.readings.tv?.model, "Test TV");
    denon.state.db = -43;
    ha.devices["switch.first"] = ha.devices["switch.first"] === "on" ? "off" : "on";
    denon.state.silent = false;
    delete ha.control.failedRead;
    await inspect(
        room,
        "new values after unresponsive HTTP peers",
        (v) => v.readings.denon?.db === -43 && outlet(v) === ha.devices["switch.first"],
        24000,
    );
    assert.ok(heos.progress(1300));
    await inspect(room, "HEOS after a pause", (v) => progress(v) === 1300);
    console.log("An idle HEOS feed accepted a new progress event in the same recording.");
    await record("finish");
    await record("discard");
    console.log("Denon and HA polled fresh values again without Refresh.");
}

function up(room, state) {
    return room.http("/api/input", {
        version: state.dial.version,
        handset: "tv",
        revision: state.dial.handsets.revision,
        x: 240,
        y: 518,
    });
}

async function pausedChannel(room, tv, name, early = false) {
    const available = (v) => v.readings.tv?.buttons && v.readings.tv?.app_id && v.readings.tv?.input_id;
    // The restored report can precede the dial's updated control version.
    // Wait for two matching frames before sending a single fresh press.
    async function ready() {
        let previous;
        return inspect(
            room,
            "stable LG controls after reconnect",
            (v) => {
                const same = available(v) && previous === v.dial.version;
                previous = available(v) ? v.dial.version : undefined;
                return same;
            },
            24000,
        );
    }
    const before = await ready();
    const keys = tv.log.keys.length;
    const controls = tv.log.controls;
    const resume = tv.pauseChannel(name);
    if (early) {
        // A queued press must require a round trip even when the previous
        // good sample is still well inside the idle timeout.
        const result = await up(room, before);
        assert.equal(result.status, 200);
    }
    await room.advance(24000);
    const state = await room.api("state");
    assert.ok(!state.readings.tv?.buttons);
    assert.ok(tv.log.controls > controls);
    if (name === "control") assert.ok(!state.readings.tv?.app_id);
    const { status } = await up(room, state);
    assert.ok([200, 400, 409].includes(status));
    await room.advance(4500);
    assert.equal(tv.log.keys.length, keys);
    resume();
    await room.advance(2000);
    const restored = await ready();
    assert.equal(tv.log.keys.length, keys, "a stale press reached the resumed TV");
    const fresh = await up(room, restored);
    assert.equal(fresh.status, 200, fresh.content?.error);
    await room.until(() => tv.log.keys.length > keys, "new LG key", 3500);
    await room.advance(900);
    assert.deepEqual(tv.log.keys.slice(keys), ["type:button\nname:UP\n\n"]);
    console.log("Paused LG", name, "stale key rejected, fresh key delivered once", { early });
}

export async function checkSilence(room, peers) {
    const { denon, ha, tv } = peers;
    const approvals = tv.log.approvals;
    await unansweredReads(room, peers);
    await pausedChannel(room, tv, "control");
    await pausedChannel(room, tv, "input");
    await pausedChannel(room, tv, "input", true);
    await pausedChannel(room, tv, "control", true);
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(ha.writes, []);
    assert.equal(tv.log.approvals, approvals);
}

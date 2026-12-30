// Keep the addresses, station and sockets. A peer that accepts requests
// but stops answering is a different failure from a connection close.
import assert from "node:assert/strict";
import { inspect } from "./outage.mjs";

async function unansweredReads(room, { denon, ha, heos }) {
    const record = (action) => room.api("denon-recording", { action });
    const progress = (v) => v.denonRecording?.heos?.last?.position_ms;
    const outlet = (v) => v.readings.home_assistant?.sub_a?.state;
    await record("start-heos");
    await inspect(room, "HEOS before silence", (v) => progress(v) === 500);
    const zone = denon.state.reads;
    const fault = { id: "switch.first", count: 0, silent: true };
    denon.state.silent = true;
    ha.control.failedRead = fault;
    await room.until(() => denon.state.reads > zone && fault.count > 0, "unanswered zone and switch reads", 12000);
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
    if (heos.progress(1300)) {
        await inspect(room, "HEOS after a pause", (v) => progress(v) === 1300);
        console.log("An idle HEOS feed accepted a new progress event in the same recording.");
    } else {
        console.log("HEOS had no subscriber at the end of the HTTP interruption.");
    }
    await record("finish");
    await record("discard");
    console.log("Denon and HA polled fresh values again without Refresh.");
}

async function pausedChannel(room, tv, name) {
    const controls = tv.log.controls;
    const inputs = tv.log.inputs;
    const resume = tv.pauseChannel(name);
    await room.advance(24000);
    const state = await room.api("state");
    console.log("Paused LG", name, {
        model: state.readings.tv?.model,
        newControls: tv.log.controls - controls,
        newInputs: tv.log.inputs - inputs,
    });
    if (name === "input" && state.readings.tv?.model) {
        // A single, deliberate synthetic Up. Do not resubmit it. Record
        // whether it reaches the application only after reading resumes.
        const { status } = await room.http("/api/input", {
            version: state.dial.version,
            handset: "tv",
            revision: state.dial.handsets.revision,
            x: 240,
            y: 518,
        });
        assert.ok([200, 400, 409].includes(status));
        await room.advance(4500);
        console.log("One Up while input stalled", status, "keys before resume", tv.log.keys.length);
    }
    resume();
    await room.advance(2000);
    await inspect(room, "LG after resuming " + name, (v) => v.readings.tv?.model === "Test TV");
}

export async function checkSilence(room, peers) {
    const { denon, ha, tv } = peers;
    const approvals = tv.log.approvals;
    await unansweredReads(room, peers);
    await pausedChannel(room, tv, "control");
    assert.deepEqual(tv.log.keys, []);
    await pausedChannel(room, tv, "input");
    console.log("LG keys after resume", tv.log.keys.length);
    if (tv.log.keys.length) assert.deepEqual(tv.log.keys, ["type:button\nname:UP\n\n"]);
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(ha.writes, []);
    assert.equal(tv.log.approvals, approvals);
}

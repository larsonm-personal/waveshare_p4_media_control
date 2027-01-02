// Reuse the real Shield handshake, ephemeral TV identity and independent
// HTTP peers. No production service or room credentials are required.
import assert from "node:assert/strict";
import { password } from "../standalone/board.mjs";
import { token } from "../standalone/assistant.mjs";
import { settingsSwipe } from "./contact.mjs";
import { sample, summarize } from "./probe.mjs";

const timing = process.argv.includes("--timing");
export async function checkpoint(room, label, measurements = {}, baseline = true) {
    const { state, events, heap, stack } = await sample(room, !timing, undefined, baseline);
    assert.ok(state.dial.commands.length);
    assert.ok(!JSON.stringify(state).includes(token));
    if (timing) {
        assert.ok(heap.psram?.largest, "missing PSRAM sample");
        assert.ok(stack.room > 0 && stack.room < 0xffffffff, "missing room stack sample");
    }
    const totals = !baseline && timing ? summarize(events) : undefined;
    // The host can observe a slow first key even when dispatch is fast.
    // Separate time behind the room owner from time until the TLS write.
    if (totals && (measurements.sent !== undefined || measurements.keyPort)) {
        const input = events.find((event) => event.tag === "input");
        assert.ok(input, "missing Webmin input");
        const port = measurements.keyPort ?? 3001;
        const packets = events.filter(
            (event) => event.tag === "tx" && event.value >>> 16 === port && event.at >= input.at,
        );
        assert.ok(packets.length, "missing key data on " + port);
        measurements.transmit = packets.map((event) => [event.at - input.at, event.value & 65535]);
    }
    console.log("combined", JSON.stringify({ label, ...measurements, heap, stack, timing: totals }));
    return state;
}

export async function exercise(room, tv, ha, receiver, press, commands, player) {
    const { chip, board, until, advance, operation, api } = room;
    const clock = () => chip.emulated_us();
    const settle = async (label, ready) => {
        for (let i = 0; i < 25; i++) {
            if (ready(await api("state"))) return checkpoint(room, label);
            await advance(150);
        }
        throw Error("No stable observation for " + label);
    };
    await settle("shield", (s) => s.readings.shield?.app_id === "org.app");
    await operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    await settle("receiver", (s) => s.readings.denon?.signal?.codec === "PCM");
    // Observe the request at the peer so the retry policy can be
    // distinguished from negotiating the replacement TLS connection.
    const requests = [];
    let controlAt;
    tv.log.controlOpen = () => {
        controlAt = clock();
    };
    tv.log.inputRequest = () => requests.push(clock());
    await operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await settle("television", (s) => s.readings.tv?.model === "Test TV" && tv.log.inputs);
    assert.ok(requests.length, "initial input request");
    const auth = { origin: "http://192.0.2.12:8123", attempt: "combined" };
    await operation("switches", { ...auth, allow_http: true, token });
    await operation("assign", { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } });
    await advance(600);
    await checkpoint(room, "assistant");
    const up = async () => {
        const count = tv.log.keys.length;
        const { dial } = await api("state");
        const input = {
            version: dial.version,
            handset: "tv",
            revision: dial.handsets.revision,
            x: 240,
            y: 518,
        };
        const start = clock();
        let arrived;
        tv.log.trace = () => (arrived = clock());
        const response = api("input", input);
        await until(() => tv.log.keys.length > count, "one LG Up at the peer", 2500);
        await response;
        const receipt = clock() - start;
        tv.log.trace = null;
        assert.equal(tv.log.keys.at(-1), "type:button\nname:UP\n\n");
        assert.equal(tv.log.keys.length, count + 1);
        return { sent: arrived - start, receipt };
    };
    const read = process.argv.includes("--dial") ? "dial" : "state";
    const viewerOption = process.argv.indexOf("--viewer-sockets");
    if (viewerOption !== -1) {
        const sockets = Number(process.argv[viewerOption + 1]);
        assert.ok(sockets === 1 || sockets === 6);
        const { viewerCycles } = await import("./viewer_cycles.mjs");
        const assistantReads = ha.reads.length;
        const receiverReads = receiver.state.reads;
        const cycles = await viewerCycles(room, { endpoint: read, sockets, timing, up, player });
        assert.ok(ha.reads.length > assistantReads, "HA polling stopped");
        assert.ok(receiver.state.reads > receiverReads, "Denon polling stopped");
        assert.equal(tv.log.keys.length, cycles);
        assert.deepEqual(commands, []);
        assert.deepEqual(ha.writes, []);
        assert.deepEqual(receiver.state.writes, []);
        await press("after-viewers");
        assert.equal(commands.length, 1);
        console.log("Viewer cycles passed", {
            cycles,
            assistantReads: ha.reads.length - assistantReads,
            receiverReads: receiver.state.reads - receiverReads,
        });
        return;
    }
    const second = room.browser();
    await advance(1100);
    await second("login", { password });
    const { dial } = await api(read);
    await api("input", { version: dial.version, page: "settings" });
    await advance(500);
    await checkpoint(room, "viewer");
    const inspect = async () => {
        let bytes = 0;
        for (let i = 0; i < 4; ++i) {
            const view = (await second(read)).dial;
            assert.ok(view.commands.length);
            bytes += Buffer.byteLength(JSON.stringify(view.commands));
            await advance(145);
        }
        return bytes;
    };
    // A blocked GET must not stop a key, local scrolling or another viewer.
    ha.control.holdRead = "switch.first";
    await api("refresh", {});
    await until(() => ha.control.resume, "held HA poll");
    const blocked = clock();
    const key = await up();
    let bytes;
    const scroll = await settingsSwipe(room, async () => {
        bytes = await inspect();
    });
    const held = clock() - blocked;
    ha.control.resume();
    const result = await checkpoint(room, "blocked", { ...key, scroll, held, bytes, read }, false);
    assert.equal(result.dial.page, "settings");
    const position = Math.round(result.dial.row * 60);
    assert.equal(position, 153, "swipe displacement");
    assert.equal(tv.log.keys.length, 1);
    assert.deepEqual(commands, []);
    const reads = ha.reads.length;
    const pulses = board.pulses;
    board.turn(3);
    await advance(500);
    await api("refresh", {});
    await until(() => ha.reads.length > reads, "HA polling recovery");
    const detents = board.pulses - pulses;
    const recovered = await checkpoint(room, "recovered", { position, detents });
    assert.equal(detents, 3);
    assert.equal(recovered.dial.page, "settings");
    // Positive (clockwise) detents scroll toward the top, 20 units each.
    assert.equal(Math.round(recovered.dial.row * 60), position - 60, "three detents after the swipe");
    let replaced;
    for (let cycle = 1; cycle <= 3; ++cycle) {
        const inputs = tv.log.inputs;
        const controls = tv.log.controls;
        const requested = requests.length;
        const at = clock();
        tv.dropInput();
        await until(() => tv.log.inputs > inputs, "replacement LG input socket", 8000);
        const arrived = clock();
        const reconnect = arrived - at;
        assert.equal(requests.length, requested + 1, "one request for the replacement socket");
        const ask = requests.at(-1);
        assert.ok(ask >= at && ask <= arrived);
        const requestGap = ask - requests.at(-2);
        const retryWait = ask - at;
        const setup = arrived - ask;
        const control = tv.log.controls === controls ? undefined : controlAt - at;
        const registration = control === undefined ? undefined : ask - controlAt;
        if (control !== undefined) {
            assert.equal(tv.log.controls, controls + 1);
            assert.ok(controlAt >= at && controlAt <= ask);
        }
        // Separate the injected gap between drops from time spent in
        // the driver, control registration and input socket setup.
        const interval = replaced === undefined ? undefined : arrived - replaced;
        replaced = arrived;
        await advance(400);
        assert.equal(tv.log.keys.length, cycle, "key replay on reconnect");
        const key = await up();
        await advance(450);
        assert.equal(tv.log.inputs, inputs + 1);
        assert.equal(tv.log.keys.length, cycle + 1);
        await checkpoint(
            room,
            "cycle" + cycle,
            { reconnect, interval, requestGap, retryWait, control, registration, setup, ...key },
            false,
        );
    }
    await second("logout", {});
    await checkpoint(room, "one-viewer");
    const beforeKey = clock();
    await press("combined-shield");
    await checkpoint(room, "player", { keyPort: 6466, elapsed: clock() - beforeKey }, false);
    await api("logout", {});
    await advance(1200);
    await api("login", { password });
    const final = await checkpoint(room, "reopened", {
        tvKeys: tv.log.keys.length,
        sockets: tv.log.inputs,
        shieldKeys: commands.length,
        receiverReads: receiver.state.reads,
        assistantReads: ha.reads.length,
    });
    assert.equal(final.readings.shield.app_id, "org.app");
    assert.equal(final.readings.tv.model, "Test TV");
    assert.equal(final.readings.denon.signal.codec, "PCM");
    assert.equal(tv.log.keys.length, 4);
    assert.equal(commands.length, 1);
    assert.deepEqual(ha.writes, []);
    assert.deepEqual(receiver.state.writes, []);
    console.log(
        "Four active clients, held HA read, local swipe, two viewers and three LG reconnects passed.",
    );
    await handsetDelivery(room, receiver, ha);
}

// Run after the last measured checkpoint so installation and recovery
// cannot affect the stable combined workload or its command totals.
async function handsetDelivery(room, receiver, ha) {
    const { api, advance, until } = room;
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const { selected: previous } = await api("remote-settings", {});
    const selected = structuredClone(previous);
    selected.remotes.receiver.mode = "ip_first";
    selected.remotes.receiver.ir = {
        destination: "infrared.wardrobe",
        device: "AVR",
        commands: { select: "ReceiverFallback" },
    };
    selected.remotes.disc = {
        profile: "panasonic-n2qaya000217",
        revision: 1,
        mode: "ir_only",
        ir: {
            destination: "infrared.wardrobe",
            device: "Player",
            commands: { select: "DiscSelect", power: "ForbiddenPower" },
        },
    };
    const update = await api("remote-settings", { previous, selected });
    const revision = update.dial.handsets.revision;
    assert.ok(update.dial.handsets.roles.includes("disc"));
    const projected = await api("remote-view", {});
    assert.equal(projected.revision, revision);
    assert.doesNotMatch(
        JSON.stringify(projected),
        /ReceiverFallback|DiscSelect|ForbiddenPower|infrared.wardrobe/,
    );
    const key = async (handset, x, y) => {
        const { dial } = await api("dial");
        return api("input", { handset, x, y, revision, version: dial.version });
    };
    // The native receiver has accepted the key when the HTTP reply is lost.
    // An uncertain receipt must not issue another key through HA.
    receiver.state.dropReply = true;
    try {
        await key("receiver", 240, 1168);
        await until(() => receiver.state.writes.length, "Denon Enter", 2600);
        await advance(2400);
    } finally {
        receiver.state.dropReply = false;
    }
    assert.deepEqual(receiver.state.writes, ["/goform/formiPhoneAppDirect.xml?MNENT"]);
    assert.deepEqual(ha.writes, []);
    await key("disc", 370, 129);
    await advance(450);
    assert.deepEqual(ha.writes, [], "Disabled power reached the emitter");
    await key("disc", 240, 912);
    await until(() => ha.writes.length, "Disc Select", 2400);
    await advance(650);
    assert.deepEqual(ha.writes, [
        {
            path: "/api/services/puck_ir/send_command",
            data: { entity_id: "infrared.wardrobe", device: "Player", command: "DiscSelect" },
        },
    ]);
    assert.equal(receiver.state.writes.length, 1);
    console.log("Lost Denon reply, protected power and a single Disc IR selection passed.");
}

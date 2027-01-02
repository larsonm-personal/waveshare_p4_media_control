// Commission disposable peers, then exercise the saved room without a viewer.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { globalAgent } from "node:https";
import { assistant, token } from "./assistant.mjs";
import { openRoom, password } from "./board.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const ha = await assistant();
const link = outage(ha.server);
const drive = new Map();
let room;
let unavailable = 0;
function route(host, port) {
    if (host === "192.0.2.20" && port === 3001) return tv.target;
    if (host === "192.0.2.10" && port === 8080) return denon.target;
    if (host === "192.0.2.12" && port === 8123) {
        if (!ha.server.listening) ++unavailable;
        return ha.target;
    }
    return null;
}

async function boot(saved) {
    room = await openRoom(folder, image, { saved, drive, route });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
}

async function tap(x, y) {
    const { board } = room;
    board.pointer({ x, y });
    board.pointer(null);
    await room.advance(520);
    assert.ok(!board.queue.length && !board.touch.unread, "touch release not consumed");
}

async function commission() {
    const { api, operation, advance } = room;
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    await operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await operation("denon", { host: "192.0.2.10", model: denon.state.model });
    const auth = { origin: "http://192.0.2.12:8123", attempt: "cutover" };
    await operation("switches", { ...auth, allow_http: true, token });
    const links = { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } };
    await operation("check-links", links);
    await operation("assign", links);
    const state = await inspect(
        room,
        "paired room",
        (v) => v.readings.tv?.on && v.readings.denon?.on && v.readings.home_assistant?.sub_a?.state === "off",
    );
    await api("volume-limit", { previous: state.volumeLimit, db: -30 });
    // Center the stock Up key before saving. No repositioning on the second boot.
    const height = (await api("remote-view", {})).profiles.tv.image.height;
    await api("remote-position", {
        role: "tv",
        revision: state.dial.handsets.revision,
        view: { x: 0.5, y: 518 / height, scale: 1 },
    });
    await advance(500);
    await api("logout", {});
    globalAgent.destroy();
    await room.until(() => room.connections === 0, "closed Webmin");
    assert.ok(room.flash);
    return room.flash;
}

async function localOnly(previous) {
    const { until, advance } = room;
    // Do not poll Webmin for readiness. Observe new traffic at each peer.
    await until(
        () =>
            tv.log.resumptions &&
            tv.log.inputs > previous.inputs &&
            denon.state.reads > previous.reads &&
            ha.reads.slice(previous.ha).includes("/api/states/switch.first"),
        "saved peers",
    );
    await advance(900);
    assert.equal(ha.writes.length, 0);
    assert.equal(denon.state.writes.length, 0);
    assert.equal(tv.log.keys.length, 0);
    assert.equal(tv.log.approvals, 1);
    await tap(233, 411); // Home -> Scenes
    ha.control.hold = true;
    await tap(127, 127); // Blu-ray
    await until(() => ha.control.release, "guarded outlet request", 12000);
    const sent = ha.traffic.indexOf("write switch.first");
    assert.ok(sent > 0);
    assert.equal(ha.traffic[sent - 1], "read switch.first");
    // Selecting a scene returns to Home. Open Scenes again to reach Cancel.
    await tap(233, 411);
    await tap(233, 264); // Cancel while the first switch is still pending.
    ha.control.hold = false;
    ha.control.release();
    await until(() => ha.devices["switch.first"] === "on", "already issued switch completed");
    await advance(500);
    console.log("Local scene started and cancellation requested with the outlet write in flight.");

    await link.stop();
    await until(() => unavailable > 0, "HA reconnect attempt", 15000);
    await tap(233, 55); // Scenes -> Home
    await tap(307, 75); // Handsets
    await tap(340, 133); // LG
    assert.equal(tv.log.keys.length, 0);
    assert.equal(room.connections, 0);
    await tap(233, 233);
    await until(() => tv.log.keys.length, "local LG Up with HA offline", 3000);
    assert.deepEqual(tv.log.keys, ["type:button\nname:UP\n\n"]);
    await tap(137, 77); // Close the handset
    assert.equal(room.connections, 0);
    assert.equal(room.fingerprint, undefined);
}

try {
    await boot();
    const saved = await commission();
    const identity = room.fingerprint;
    assert.ok(identity);
    await room.stop();
    const previous = { inputs: tv.log.inputs, reads: denon.state.reads, ha: ha.reads.length };
    await boot(saved);
    await localOnly(previous);
    await room.api("state", undefined, 401);
    await room.api("login", { password });
    assert.equal(room.fingerprint, identity);
    const before = await room.api("state");
    assert.equal(before.dial.page, "home");
    assert.equal(before.pairing, false);
    assert.equal(before.volumeLimit, undefined);
    assert.equal(before.sceneResults.length, 1);
    assert.equal(before.sceneResults[0].state, "cancelled");
    assert.equal(before.sceneResults[0].unconfirmed, "Plug A");
    // The saved ceiling is only disclosed in a newly approved setup window.
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    assert.equal((await room.api("state")).volumeLimit.db, -30);
    const reads = ha.reads.length;
    await link.start();
    await inspect(
        room,
        "outlet readback",
        (v) =>
            ha.reads.slice(reads).includes("/api/states/switch.first") &&
            v.readings.home_assistant?.sub_a?.state === "on",
    );
    // Include the outlet settle interval and the first scene retry deadline.
    await room.advance(4100);
    assert.equal(ha.writes.length, 1);
    assert.equal(ha.writes[0].data.entity_id, "switch.first");
    assert.ok(ha.writes[0].path.endsWith("/turn_on"));
    assert.equal(tv.log.approvals, 1);
    assert.ok(!tv.log.requests.some((uri) => uri.endsWith("switchInput") || uri.endsWith("turnOff")));
    assert.equal(denon.state.writes.length, 0);
    assert.deepEqual(tv.log.keys, ["type:button\nname:UP\n\n"]);
    console.log("Saved room, local cancel, direct LG key during HA loss and Webmin recovery passed.");
    await room.stop();
    process.exit(0);
} catch (error) {
    console.error(error.stack);
    process.exit(1);
}

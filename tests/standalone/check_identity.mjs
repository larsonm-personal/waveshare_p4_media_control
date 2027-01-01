// A local address can outlive the service that the user approved.
// Compare abrupt and orderly closes. All endpoints are loopback fixtures.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key, otherCert, otherKey] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const otherTv = await television({ cert: readFileSync(otherCert), key: readFileSync(otherKey) });
const newAddress = "192.0.2.21";
const moved = await television({ cert: readFileSync(cert), key: readFileSync(key) }, newAddress);
const original = await receiver();
const different = await receiver();
different.state.model = "AVR-X2800H";
different.state.db = -61;
const matching = await receiver();
matching.state.db = -52;
const avrLink = outage(original.server);
const wrongLink = outage(different.server);
const tvLink = outage(tv.server);
const otherTvLink = outage(otherTv.server);

const avr = "192.0.2.10";
const lg = "192.0.2.20";
// The emulator registers each guest destination once. Change the
// loopback port it uses for subsequent connections, keeping the same
// registered target and guest address throughout.
const zone = { ...original.target };
const screen = { ...tv.target };
function route(host, port) {
    if (host === avr && port === 8080) return zone;
    if (host === lg && port === 3001) return screen;
    if (host === newAddress && port === 3001) return moved.target;
    return null;
}

const room = await openRoom(folder, image, { route });
const active = (v) => v.readings.tv?.model === "Test TV";
const volume = (v) => v.readings.denon?.db;
const unavailable = (v) => v.readings.denon?.error || v.readings.denon?.stale;

async function fastReplacement() {
    // The replacement is reachable before the old connection closes.
    zone.port = different.target.port;
    await avrLink.stop();
    await room.until(
        () => different.state.identifications > 0 || different.state.reads > 0,
        "new receiver",
        14000,
    );
    await room.advance(5500);
    const view = await room.api("state");
    assert.ok(different.state.identifications > 0);
    assert.equal(different.state.reads, 0);
    assert.ok(unavailable(view));
    console.log("An immediate Denon replacement failed its model check before any zone reads.");
    await avrLink.start();
    original.state.db = -41;
    zone.port = original.target.port;
    await wrongLink.stop();
    await inspect(room, "original Denon", (v) => volume(v) === -41);
}

async function afterGap() {
    await avrLink.stop();
    await inspect(room, "receiver unavailable", unavailable);
    const prior = different.state.identifications;
    const reads = different.state.reads;
    zone.port = different.target.port;
    await wrongLink.start();
    await room.until(() => different.state.identifications > prior, "replacement model check", 14000);
    await room.advance(5500);
    const view = await room.api("state");
    assert.ok(unavailable(view));
    assert.equal(different.state.reads, reads);
    console.log("After a gap Denon refused the other model before reading its zone.");
    // A persistent zone response following a nonpersistent model reply
    // cannot turn the second socket into an identified one.
    function closeIdentity(req, res) {
        if (req.url === "/goform/Deviceinfo.xml") res.setHeader("Connection", "close");
    }
    matching.server.prependListener("request", closeIdentity);
    zone.port = matching.target.port;
    await wrongLink.stop();
    await inspect(room, "another receiver with matching model", (v) => volume(v) === matching.state.db);
    await room.until(() => matching.state.reads >= 3, "mixed connection policy", 14000);
    matching.server.removeListener("request", closeIdentity);
    assert.ok(matching.state.identifications >= matching.state.reads + (matching.state.diagnostics ?? 0));
    console.log("An identity-only close did not authorize a subsequent persistent connection.");
    console.log("A different peer advertising the saved Denon model supplied the new volume.");
}

async function cleanClose() {
    // A successful HTTP response can ask the client to close. The next
    // request needs another connection without seeing an I/O error first.
    matching.server.prependListener("request", (_req, res) => res.setHeader("Connection", "close"));
    const attempts = matching.state.identifications;
    matching.state.db = -53;
    await inspect(room, "successful nonpersistent read", (v) => volume(v) === matching.state.db);
    const count = matching.state.identifications - attempts;
    assert.ok(count >= 2 && count <= 6, "bounded verification on a close after every response");
    const prior = different.state.identifications;
    const reads = different.state.reads;
    await wrongLink.start();
    zone.port = different.target.port;
    await room.advance(8500);
    const view = await room.api("state");
    console.log("Denon after a successful Connection close", {
        identifications: different.state.identifications - prior,
        reads: different.state.reads - reads,
        volume: volume(view),
    });
    assert.ok(different.state.identifications > prior);
    assert.equal(different.state.reads, reads);
    assert.equal(different.state.diagnostics ?? 0, 0);
    assert.ok(unavailable(view));
    room.board.turn(-1);
    await room.advance(1500);
    assert.deepEqual(different.state.writes, []);
    console.log("The replacement supplied no zone or diagnostic and received no command.");
    zone.port = matching.target.port;
    await wrongLink.stop();
    await inspect(room, "return of matching model", (v) => volume(v) === matching.state.db);
    await room.advance(1800);
    assert.deepEqual(matching.state.writes, []);
    room.board.turn(-1);
    await inspect(room, "one fresh step", (v) => volume(v) === -53.5);
    console.log("One deliberate turn reached the second receiver of the same model.");
}

async function rejectedKey() {
    const approved = tv.log.approvals;
    tv.rejectKey(true);
    await tvLink.stop();
    await tvLink.start();
    await inspect(room, "rejected TV key", (v) => v.readings.tv?.error === "Pair the TV again.");
    const connections = tvLink.connections;
    tv.rejectKey(false);
    await room.advance(12000);
    assert.equal(tvLink.connections, connections);
    console.log("TV after registration rejection", tvLink.connections - connections, "new connections");
    await room.api("refresh", {});
    await inspect(room, "TV after user refresh", active);
    assert.equal(tv.log.approvals, approved);
    console.log("Refresh recovered after a temporary registration rejection without a new prompt.");
}

async function changedTv() {
    screen.port = otherTv.target.port;
    await tvLink.stop();
    await room.until(() => otherTvLink.connections > 0, "contact with replacement TV", 13000);
    await room.until(() => otherTv.log.errors.length, "TLS refusal at the replacement TV", 5000);
    assert.equal(otherTv.log.controls, 0);
    assert.equal(otherTv.log.approvals, 0);
    assert.equal(otherTv.log.resumptions, 0);
    console.log("The replacement LG got a failed TLS handshake and no registration.");

    await inspect(room, "no stale keys accepted", (v) => !v.readings.tv?.buttons);
    const resumed = tv.log.resumptions;
    await tvLink.start();
    screen.port = tv.target.port;
    await inspect(room, "return of original TV", (v) => active(v) && v.readings.tv.buttons, 22000);
    assert.ok(tv.log.resumptions > resumed);
    assert.equal(tv.log.approvals, 1);
    console.log("The original TV recovered in the same boot without another approval.");
}

async function changedAddress() {
    // Use the same identity at a new IP and a different one at the old IP.
    // Neither discovery nor a successful TLS handshake authorizes replacement.
    const failures = otherTv.log.errors.length;
    screen.port = otherTv.target.port;
    await tvLink.stop();
    await room.until(() => otherTv.log.errors.length > failures, "other responder at old address", 20000);
    await room.api("allow-pairing", { allow: true, password });
    await room.api("tv", { host: newAddress, attempt: "missing-review" }, 409);
    await room.api("tv", { host: newAddress, replace: "192.0.2.22", attempt: "changed" }, 409);
    assert.equal(moved.log.controls, 0);
    await room.operation("tv", { host: newAddress, replace: lg, attempt: "replace" });
    await inspect(room, "explicit replacement TV", (v) => active(v) && v.readings.tv.buttons);
    assert.equal(otherTv.log.controls, 0);
    assert.equal(moved.log.approvals, 1);
    assert.ok(moved.log.resumptions > 0);
    assert.deepEqual(moved.log.keys, []);
    console.log("A moved TV required explicit replacement before approval at the new IP.");
}

try {
    await room.until(() => room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host: avr, model: original.state.model });
    await room.api("volume-limit", { previous: info.volumeLimit, db: -40 });
    await room.operation("tv", { host: lg, attempt: "original" });
    await inspect(room, "original Denon and TV", (v) => volume(v) === -45 && active(v));
    await fastReplacement();
    await afterGap();
    await cleanClose();
    await rejectedKey();
    await changedTv();
    await changedAddress();
    for (const peer of [original, different]) assert.deepEqual(peer.state.writes, []);
    assert.equal(matching.state.writes.length, 1);
    assert.match(matching.state.writes[0], /AppVolume\.xml/);
    assert.equal(matching.state.db, -53.5);
    for (const peer of [tv, otherTv]) assert.deepEqual(peer.log.keys, []);
    process.exit(0);
} catch (error) {
    console.error(error, room.board.serial.slice(-800));
    process.exit(1);
}

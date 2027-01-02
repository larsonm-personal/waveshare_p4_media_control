// Service restarts under an unchanged station lease. The mock endpoints
// disappear independently of the guest network, TLS identity and settings.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assistant, token } from "./assistant.mjs";
import { openRoom, password } from "./board.mjs";
import { player } from "./heos.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { captureActions } from "./capture.mjs";
import { checkSwitchReplies } from "./switch_replies.mjs";
import { checkSilence } from "./silence.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const host = "192.0.2.10";
const denon = await receiver();
const heos = await player(host);
const ha = await assistant();
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const endpoints = {
    "192.0.2.10:8080": denon.target,
    "192.0.2.10:1255": heos.target,
    "192.0.2.12:8123": ha.target,
    "192.0.2.20:3001": tv.target,
};
const music = outage(heos.server);
const receiverLink = outage(denon.server);
const automation = outage(ha.server);
const screen = outage(tv.server);
const route = (ip, port) => endpoints[ip + ":" + port];
const config = JSON.parse(readFileSync(new URL("../../src/defaults/room.json", import.meta.url)));
config.switches.lamp = { label: "Lamp", via: "home_assistant", feedback: "state" };
const files = new Map([["room.jsonc", Buffer.from(JSON.stringify(config))]]);
let s = await openRoom(folder, image, { route, drive: files });

async function recording() {
    const record = captureActions(s);
    const event = (v) => v.denonRecording?.heos?.last;
    const playing = (v) => event(v)?.position_ms === 500;
    await record("start-heos");
    const first = await inspect(s, "first HEOS event", playing);
    const before = music.connections;
    await music.stop();
    await inspect(s, "lost HEOS stream", (v) => event(v)?.state === "UNAVAILABLE");
    await music.start();
    await s.advance(9000);
    const after = await s.api("state");
    assert.equal(after.denonRecording.phase, "recording");
    assert.ok(after.denonRecording.count > first.denonRecording.count);
    assert.equal(after.readings.denon.db, -45);
    console.log("HEOS after restart", event(after)?.state, "new connections", music.connections - before);
    assert.ok(playing(after));
    assert.ok(music.connections > before);
    assert.ok(event(after).at_ms > event(first).at_ms);
    await record("finish");
    await record("discard");
    await record("start-heos");
    await inspect(s, "HEOS in a fresh capture", playing);
    assert.ok(music.connections > before);
    await record("finish");
    await record("discard");
    console.log("A fresh comparison subscribed to HEOS without re-pairing.");
}

async function equipment() {
    const account = { origin: "http://192.0.2.12:8123", attempt: "test" };
    await s.operation("switches", { ...account, allow_http: true, token });
    await s.operation("assign", {
        ...account,
        switches: { sub_a: "switch.first", sub_b: "switch.second", lamp: "light.lamp" },
    });
    await s.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    const outlet = (v) => v.readings.home_assistant?.sub_a?.state;
    const ready = (v) => v.readings.tv?.model === "Test TV";
    await inspect(s, "all clients", (v) => ready(v) && outlet(v) === "off");
    await s.until(() => tv.log.inputs > 0, "initial input stream");
    const controls = tv.log.controls;
    const resume = tv.pauseChannel("both");
    await s.advance(24000);
    const silent = await s.api("state");
    assert.ok(!ready(silent));
    assert.ok(!silent.readings.tv?.buttons);
    assert.ok(tv.log.controls > controls);
    console.log("Silence on both TV channels revoked stale readings and keys.");
    const approvals = tv.log.approvals;
    const resumes = tv.log.resumptions;
    const inputs = tv.log.inputs;
    await Promise.all([receiverLink.stop(), automation.stop(), screen.stop()]);
    resume();
    // No loss of the puck's own IP. The existing Webmin session must work.
    await s.advance(9000);
    const failed = await s.api("state");
    console.log("During outage", failed.readings.denon?.error, failed.readings.tv?.error, outlet(failed));
    assert.ok(failed.readings.denon?.error || failed.readings.denon?.stale);
    assert.ok(!ready(failed));
    assert.equal(outlet(failed), "unavailable");
    denon.state.db = -49;
    ha.devices["switch.first"] = "on";
    await Promise.all([receiverLink.start(), automation.start(), screen.start()]);
    await inspect(
        s,
        "receiver, TV and switch recovery",
        (v) => v.readings.denon?.db === -49 && ready(v) && outlet(v) === "on",
        22000,
    );
    await s.until(() => tv.log.inputs > inputs, "input stream");
    assert.equal(tv.log.approvals, approvals);
    assert.ok(tv.log.resumptions > resumes);
    assert.deepEqual(tv.log.keys, []);
    assert.deepEqual(ha.writes, []);
    assert.deepEqual(denon.state.writes, []);
    console.log("Denon, webOS and HA recovered with changed readings, no refresh, writes or new approvals.");
}

async function leases() {
    const approvals = tv.log.approvals;
    const saved = s.flash;
    const drive = s.drive;
    async function reboot(lease) {
        await s.stop();
        s = await openRoom(folder, image, { route, saved, drive, lease });
        await s.until(() => s.board.serial.includes("Webmin ready"), "Webmin on " + lease.ip);
        await s.api("state", undefined, 401);
        await s.api("login", { password });
    }
    // The emulator supplies a lease at boot. This is an address-change
    // check with persisted settings, not a simulation of the radio driver.
    const substitute = await assistant();
    endpoints["192.0.2.12:8123"] = substitute.target;
    await s.stop();
    s = await openRoom(folder, image, { route, saved, drive, lease: { ssid: "Other fixture" } });
    await s.advance(10500);
    assert.ok(!s.board.serial.includes("Webmin ready"));
    assert.equal(substitute.control.attempts, 0);

    // Both servers are still reachable on this prefix, but a different
    // subnet cannot inherit the old unencrypted HTTP credential.
    await reboot({ ip: "192.0.2.42", prefix: 25 });
    await inspect(s, "healthy independent receiver", (v) => v.readings.denon?.db === -49);
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    await s.operation(
        "switches",
        {
            origin: "http://192.0.2.12:8123",
            attempt: "other",
            allow_http: true,
        },
        400,
    );
    await s.advance(8800);
    const blocked = await s.api("state");
    assert.equal(blocked.connected.home_assistant, false);
    assert.match(blocked.readings.home_assistant.error, /HTTP access blocked/);
    assert.equal(substitute.control.attempts, 0);
    console.log("A different SSID and a changed mask sent zero requests to the substitute HA.");

    await reboot({ ip: "198.51.100.8", gateway: "198.51.100.1" });
    const onOtherLan = await s.api("state");
    for (const id of ["tv", "home_assistant", "denon"]) assert.equal(onOtherLan.connected[id], false, id);
    console.log("The new subnet excluded all three saved local addresses.");
    assert.equal(substitute.control.attempts, 0);
    substitute.server.close();
    endpoints["192.0.2.12:8123"] = ha.target;
    await reboot({ ip: "192.0.2.42" });
    await inspect(
        s,
        "clients on the original subnet",
        (v) =>
            v.readings.tv?.model === "Test TV" &&
            v.readings.denon?.db === -49 &&
            v.readings.home_assistant?.sub_a?.state === "on",
    );
    assert.equal(tv.log.approvals, approvals);
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(ha.writes, []);
    assert.deepEqual(tv.log.keys, []);
    console.log("Cold boot at a new address on the original subnet restored all three clients.");
}

try {
    await s.until(() => s.board.serial.includes("Webmin ready"), "startup");
    await s.api("login", { password });
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    await s.operation("denon", { host, model: "AVR-X3900H" });
    await inspect(s, "receiver", (v) => v.readings.denon?.db === -45);
    await recording();
    await equipment();
    await leases();
    await checkSwitchReplies(s, ha, denon, tv);
    await checkSilence(s, { denon, ha, heos, tv });
    process.exit(0);
} catch (error) {
    console.error(error, s.board.serial.slice(-1000));
    process.exit(1);
}

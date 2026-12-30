// Service restarts under an unchanged station lease. The mock endpoints
// disappear independently of the guest network, TLS identity and settings.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assistant, token } from "./assistant.mjs";
import { openRoom, password } from "./board.mjs";
import { player } from "./heos.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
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
let s = await openRoom(folder, image, { route });

async function recording() {
    const record = (action) => s.api("denon-recording", { action });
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
    // A recovery improvement should not have to preserve the old failure.
    if (!playing(after)) {
        await s.api("refresh", {});
        await s.advance(1500);
        console.log("HEOS after refresh", event(await s.api("state"))?.state);
    }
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
    await s.operation("assign", { ...account, switches: { sub_a: "switch.first", sub_b: "switch.second" } });
    await s.operation("tv", { host: "192.0.2.20" });
    const outlet = (v) => v.readings.home_assistant?.sub_a?.state;
    const ready = (v) => v.readings.tv?.model === "Test TV";
    await inspect(s, "all clients", (v) => ready(v) && outlet(v) === "off");
    await s.until(() => tv.log.inputs > 0, "initial input stream");
    const controls = tv.log.controls;
    const paused = tv.pause();
    assert.ok(paused >= 2);
    await s.advance(24000);
    const silent = await s.api("state");
    console.log("Paused TV streams", paused, "still shown with model", ready(silent), "new sessions", tv.log.controls - controls);
    const approvals = tv.log.approvals;
    const resumes = tv.log.resumptions;
    const inputs = tv.log.inputs;
    await Promise.all([receiverLink.stop(), automation.stop(), screen.stop()]);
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
    await reboot({ ip: "198.51.100.8", gateway: "198.51.100.1" });
    const onOtherLan = await s.api("state");
    for (const id of ["tv", "home_assistant", "denon"]) assert.equal(onOtherLan.connected[id], false, id);
    console.log("The new subnet excluded all three saved local addresses.");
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

// Run the interactive worker with the same fixed first-login entropy as
// the standalone checks. The normal launcher always uses fresh randomness.
import { rehearse } from "./rehearse.mjs";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { api, fingerprint, signOut, waitFor, commission } from "./virtual_client.mjs";
import { setTimeout as delay } from "node:timers/promises";
import { entropy, password } from "./board.mjs";
import { isolated, lease, loopback, webPort } from "../../desktop/firmware/host/isolated.mjs";
import { flashFile } from "../../desktop/firmware/host/disk.mjs";
import { virtualRoom } from "../../desktop/firmware/host/virtual.mjs";

const [folder, image] = process.argv.slice(2);
assert.ok(folder && image, "Provide the emulator folder and merged live image.");
const fixture = { ip: "192.0.2.10", name: "receiver.test", ports: [[8080, { host: loopback, port: 12345 }]] };
const net = isolated([fixture]);
assert.deepEqual(net.route(fixture.ip, 8080), { host: loopback, port: 12345 });
for (const host of [
    "192.0.2.11",
    "203.0.113.1",
    "192.168.1.10",
    "127.0.0.1",
    "239.255.255.250",
    "example.org",
]) {
    assert.equal(net.route(host, 8080), null);
}
assert.equal(net.route(fixture.ip, 80), null);
assert.equal(isolated([]).route(fixture.ip, 8080), null);
assert.throws(() => isolated([{ ...fixture, ip: "192.168.1.10" }]));
assert.throws(() => isolated([{ ...fixture, ports: [[8080, { host: "192.168.1.10", port: 80 }]] }]));
async function dns(name) {
    const labels = name.split(".").flatMap((s) => [s.length, ...Buffer.from(s)]);
    const data = Buffer.from([0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, ...labels, 0, 0, 1, 0, 1]);
    let result;
    await net.datagram({ host: lease.gateway, port: 53, data }, (ip, port, bytes) => {
        assert.equal(ip, lease.gateway);
        assert.equal(port, 53);
        result = bytes;
    });
    return result;
}
assert.equal((await dns(fixture.name)).subarray(-4).join("."), fixture.ip);
assert.equal((await dns("outside.example")).readUInt16BE(2) & 15, 3);
for (const [host, port] of [
    ["224.0.0.251", 5353],
    ["239.255.255.250", 1900],
    ["8.8.8.8", 53],
]) {
    await net.datagram({ host, port, data: Buffer.from("not a search") }, () =>
        assert.fail("Unexpected reply"),
    );
}
console.log("Unregistered, missing, multicast and household routes denied. DNS stayed local.");

const profile = mkdtempSync(join(tmpdir(), "room-control-"));
const previous = process.env.LOCALAPPDATA;
process.env.LOCALAPPDATA = profile;
const live = join(profile, "MediaPuck", "ESP-EMU", "controller.dpapi");
flashFile(live).save({ drive: new Map() });
const hash = () => createHash("sha256").update(readFileSync(live)).digest("hex");
const before = hash();
let room, resolveBoot, rejectBoot;
async function boot(reset = false, session) {
    const started = new Promise((resolve, reject) => {
        resolveBoot = resolve;
        rejectBoot = reject;
    });
    const timer = setTimeout(() => rejectBoot(Error("Virtual puck failed to start")), 45000);
    try {
        if (session) await room.session(session);
        else await room.boot(undefined, reset);
        await started;
    } finally {
        clearTimeout(timer);
    }
}
try {
    room = await virtualRoom({ folder, image, entropy }, (event) => {
        if (event.type === "error") rejectBoot(Error(event.reason));
        if (event.type === "boot") {
            if (event.port) resolveBoot();
            else rejectBoot(Error("Missing Webmin listener"));
        }
    });
    assert.equal(room.address.address, loopback);
    assert.equal(room.address.port, webPort);
    let { devices } = room;
    const cable = isolated(structuredClone(devices.peers));
    const serviceByPort = new Map([
        [8080, "denon"],
        [1255, "heos"],
        [3001, "tv"],
        [8123, "assistant"],
        [6466, "shield"],
        [6467, "shield"],
        [8009, "cast"],
    ]);
    for (const name of Object.keys(devices.snapshot().online)) {
        await devices.setOnline(name, false);
        assert.equal(devices.snapshot().online[name], false);
        for (const { ip, ports } of devices.peers) {
            for (const [port] of ports)
                assert.equal(Boolean(cable.route(ip, port)), serviceByPort.get(port) !== name);
        }
        await devices.setOnline(name, true);
    }
    assert.deepEqual(devices.snapshot().events, []);
    await boot();
    await api("state", null, 403, lease.ip + ":18443");
    await api("state", null, 401);
    await api("login", { password });
    const first = fingerprint;
    assert.equal((await api("state")).dial.page, "network");
    await delay(1150);
    await api("allow-pairing", { allow: true, password });
    await commission(devices, undefined, true);
    await waitFor("Shield route", async () => (await api("state")).dial.castReady);
    await api("cast", { action: "start" });
    await waitFor(
        "Cast status",
        async () => (await api("state")).readings.cast?.playback?.position_ms === 42125,
    );
    devices.press("cast", "play");
    await waitFor("Cast play", async () => (await api("state")).readings.cast?.playback?.state === "PLAYING");
    devices.press("cast", "pause");
    await waitFor("Cast pause", async () => (await api("state")).readings.cast?.playback?.state === "PAUSED");
    await api("cast", { action: "stop" });
    const { id } = await api("denon-recording", { action: "start-heos" });
    await waitFor(
        "HEOS current player",
        async () => (await api("state")).denonRecording?.heos?.last?.position_ms === 500,
    );
    await api("denon-recording", { action: "discard", id });
    const activity = devices.snapshot().events;
    assert.ok(activity.some((e) => e.name === "heos" && e.action === "player/get_now_playing_media"));
    assert.ok(activity.some((e) => e.name === "cast" && e.action === "media"));
    console.log("Separate Cast and HEOS observations matched the Shield and receiver.");
    const press = (name, key) => {
        const before = devices.snapshot().events.at(-1).sequence;
        assert.ok(devices.press(name, key));
        const events = devices.snapshot().events.filter((e) => e.sequence > before);
        assert.deepEqual(events, [{ sequence: before + 1, name, action: key, source: "remote" }]);
    };
    assert.equal(devices.press("denon", "constructor"), false);
    assert.equal(devices.press("assistant", "switch.unknown"), false);
    const route = await api("route-recording", { action: "start" });
    const diagram = () => devices.snapshot().wiring;
    assert.deepEqual(diagram().video, ["Shield", "Denon MPLAY", "HDMI 1", "TV"]);
    press("tv", "home");
    await waitFor(
        "built-in TV app",
        async () => (await api("state")).readings.tv?.app_id === "com.webos.app.home",
    );
    assert.deepEqual(diagram().video, ["TV app", "TV"]);
    devices.configure("followReceiver", true);
    press("denon", "disc");
    await waitFor("receiver selection followed on HDMI 1", async () => {
        const { readings: r } = await api("state");
        return r.denon?.input === "BD" && r.tv?.input_id === "HDMI_1";
    });
    const path = diagram();
    assert.deepEqual(path.video, ["Disc", "Denon BD", "HDMI 1", "TV"]);
    const cause = path.history.findLast((row) => row.source === "remote" && row.target === "input");
    const effect = path.history.findLast((row) => row.source === "hdmi");
    assert.equal(effect.id, cause.id);
    assert.equal(effect.value, "com.webos.app.hdmi1");
    const protocol = devices.snapshot().events;
    assert.ok(
        protocol.some((row) => row.source === "hdmi" && row.name === "tv" && row.action === effect.value),
    );
    const recording = await api("route-recording", { action: "download", id: route.id });
    const tvRows = recording.events.filter((row) => row.device === "tv");
    const avrRows = recording.events.filter((row) => row.device === "denon");
    assert.equal(avrRows[0].input, "MPLAY");
    assert.equal(avrRows.at(-1).input, cause.value);
    assert.equal(tvRows[0].input_id, "HDMI_1");
    assert.ok(tvRows.some((row) => row.app_id === "com.webos.app.home" && !row.input_id));
    assert.equal(tvRows.at(-1).input_id, "HDMI_1");
    devices.configure("followReceiver", false);
    console.log("Diagram, HDMI trace and guest route recording agreed on TV app and both HDMI 1 sources.");
    press("denon", "softer");
    press("assistant", "switch.rack_a");
    press("tv", "hdmi2");
    press("shield", "app");
    await waitFor("physical changes by subscriptions and ordinary polls", async () => {
        const { readings: r } = await api("state");
        return (
            r.denon?.input === "BD" &&
            r.denon.db === -45.5 &&
            r.home_assistant?.sub_a?.state === "on" &&
            r.tv?.app_id === "com.webos.app.hdmi2" &&
            r.shield?.app_id === "org.new"
        );
    });
    press("shield", "app");
    await devices.setOnline("tv", false);
    press("tv", "hdmi1");
    await devices.setOnline("tv", true);
    await waitFor("fresh TV app after reconnect", async () => {
        const { tv } = (await api("state")).readings;
        return tv?.app_id === "com.webos.app.hdmi1" && !tv.stale && !tv.error;
    });
    console.log("Physical remote actions observed once and offline TV change read after reconnect.");
    const disk = await room.usb({ action: "read" });
    const original = new Map(disk.files).get("room.jsonc");
    const edited = Buffer.concat([
        Buffer.from("// Isolated USB edit\n"),
        Buffer.from(original, "base64"),
    ]).toString("base64");
    assert.ok(
        (await room.usb({ action: "write", version: disk.version, files: [["room.jsonc", edited]] })).saved,
    );
    const beforeRestart = devices.snapshot();
    // The HTTP helper uses no connection pool. Discard the only browser state.
    signOut();
    await boot();
    await api("state", null, 401);
    assert.equal(fingerprint, first);
    await api("login", { password });
    await waitFor("paired clients after browser close and reboot", async () => {
        const state = await api("state");
        const current = devices.snapshot();
        return (
            state.connected.denon &&
            state.readings.tv?.model === "Test TV" &&
            state.readings.shield?.app_id === "org.app" &&
            current.tv.resumptions > beforeRestart.tv.resumptions &&
            current.shield.sessions > beforeRestart.shield.sessions &&
            current.events.some(
                (event) =>
                    event.sequence > beforeRestart.events.at(-1).sequence &&
                    event.name === "assistant" &&
                    event.action === "read",
            )
        );
    });
    assert.equal(new Map((await room.usb({ action: "read" })).files).get("room.jsonc"), edited);
    const name = "paired-room";
    const token = devices.setup("token").token;
    const saved = devices.snapshot();
    await room.session({ action: "save", name });
    assert.deepEqual((await room.session({ action: "list" })).names, [name]);
    devices.press("denon", "mute");
    await assert.rejects(room.session({ action: "resume", name: "absent" }));
    assert.equal(room.devices, devices);
    signOut();
    await boot(false, { action: "resume", name });
    assert.notEqual(room.devices, devices);
    devices = room.devices;
    assert.equal(devices.setup("token").token, token);
    assert.deepEqual(devices.snapshot().denon, saved.denon);
    assert.deepEqual(devices.snapshot().assistant, saved.assistant);
    assert.equal(new Map((await room.usb({ action: "read" })).files).get("room.jsonc"), edited);
    await api("login", { password });
    assert.equal(fingerprint, first);
    await waitFor("restored links", async () => {
        const { readings: r } = await api("state");
        return (
            r.denon?.db === saved.denon.db &&
            r.tv?.model === "Test TV" &&
            r.shield?.app_id === "org.app" &&
            r.home_assistant?.sub_a?.state === "on"
        );
    });
    assert.ok(!devices.snapshot().events.some((e) => e.action === "prompt"));
    assert.ok(devices.snapshot().tv.resumptions && devices.snapshot().shield.sessions);
    const { script } = await room.session({ action: "export" });
    assert.ok(!JSON.stringify(script).includes(token));
    await room.session({ action: "replay", script });
    console.log(
        "Private room restored USB, Webmin and paired links without prompts. Anonymous replay matched.",
    );
    await api("allow-pairing", { allow: true, password });
    await rehearse(room, api, waitFor);
    await room.session({ action: "replay", script: (await room.session({ action: "export" })).script });
    await boot(true);
    assert.equal(room.devices, devices);
    await api("state", null, 401);
    assert.notEqual(fingerprint, first);
    await api("login", { password });
    assert.equal((await api("state")).connected.denon, false);
    assert.equal(new Map((await room.usb({ action: "read" })).files).get("room.jsonc"), original);
    await boot(false, { action: "new" });
    assert.notEqual(room.devices.setup("token").token, token);
    assert.equal(room.devices.snapshot().shield.paired, false);
    assert.equal(room.devices.snapshot().denon.db, -45);
    assert.deepEqual((await room.session({ action: "list" })).names, [name]);
} finally {
    await room?.close();
    assert.equal(hash(), before);
    if (previous === undefined) delete process.env.LOCALAPPDATA;
    else process.env.LOCALAPPDATA = previous;
    rmSync(profile, { recursive: true, force: true });
}
assert.ok(!existsSync(room.workspace));
console.log(
    "Factory setup, saved TV, Shield, Denon and HA links, USB persistence, reset and cleanup passed.",
);

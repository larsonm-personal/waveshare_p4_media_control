import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { assistant, token } from "./assistant.mjs";
import { begin } from "../migration/device.mjs";
const [folder, image] = process.argv.slice(2);
const ha = await assistant();
const origin = "http://192.0.2.12:8123";
const route = (host, port) => (host === "192.0.2.12" && port === 8123 ? ha.target : null);
const drive = new Map();
const protectedKeys = [
    "power",
    "sleep",
    "zone2",
    "quick_1",
    "quick_2",
    "quick_3",
    "quick_4",
    "volume_up",
    "volume_down",
    "mute",
];
function edit(name, update) {
    const doc = JSON.parse(readFileSync(new URL("../../src/defaults/" + name + ".json", import.meta.url)));
    update(doc);
    drive.set(name + ".jsonc", Buffer.from(JSON.stringify(doc)));
}
edit("room", (room) => {
    room.switches.lamp = { label: "Lamp", via: "home_assistant", feedback: "state" };
    room.lighting_scenes = { movie: { label: "Movie" } };
    // A saved USB edit can contain IR assignments the editor never offers.
    const denon = room.remotes.receiver;
    denon.mode = "ir_only";
    denon.ir = { destination: "infrared.wardrobe", device: "Denon", commands: {} };
    denon.overrides = {};
    for (const id of protectedKeys) {
        denon.ir.commands[id] = id;
        denon.overrides[id] = { action: { action: "remote.ir" } };
    }
    room.remotes.tv.mode = "ip_first";
    room.remotes.tv.ir = { destination: "infrared.wardrobe", device: "LG", commands: { up: "Up" } };
});
edit("pages/home", (home) => {
    home.right = {
        device: "home_assistant",
        action: "switch",
        target: "lamp",
        value: "on",
        label: "Lamp on",
    };
    home.left = { device: "home_assistant", action: "activate_scene", target: "movie", label: "Movie" };
});
let s;
async function boot(saved) {
    s = await openRoom(folder, image, { route, drive, saved });
    await s.until(() => s.board.serial.includes("Webmin ready"), "boot");
    await s.api("login", { password });
    const view = await s.api("state");
    assert.ok(!view.remoteError, view.remoteError);
    await s.api("input", { page: "home", version: view.dial.version });
    await s.advance(1100);
    return s.api("allow-pairing", { allow: true, password });
}
async function sample(role, state) {
    for (let i = 0; i < 18; i++) {
        const view = await s.api("state");
        if (view.readings.home_assistant?.[role]?.state === state) return view;
        await s.advance(220);
    }
    throw Error("Missing " + role + " " + state);
}
async function lampTrial(label) {
    const { dial } = await s.api("state");
    const trial = await begin(s, label, 8123);
    const count = ha.writes.length;
    ha.control.trace = trial?.seen;
    await s.api("input", { version: dial.version, gesture: "touch 401 233 401 233" });
    if (label !== "ha-unchanged") await sample("lamp", "on");
    if (label === "ha-lost") await s.advance(1450);
    if (label === "ha-unchanged") await s.advance(320);
    ha.control.trace = null;
    assert.equal(ha.writes.length - count, label === "ha-unchanged" ? 0 : 1);
    await trial?.finish(ha.writes.length - count);
}
async function press(x, y) {
    const { dial } = await s.api("state");
    return s.api("input", { version: dial.version, gesture: `touch ${x} ${y} ${x} ${y}` });
}
try {
    const start = await boot();
    assert.equal(start.connected.home_assistant, false);
    const form = { origin, token, attempt: "browser", allow_http: true };
    await s.operation("switches", { ...form, allow_http: false }, 400);
    await s.operation("switches", { ...form, origin: "http://192.0.3.1" }, 400);
    assert.equal(ha.reads.length, 0);
    // A server or token edit while finding channels retires the old ticket.
    const original = Buffer.from(drive.get("home_assistant.jsonc"));
    ha.control.holdDiscovery = true;
    const earlier = await s.api("switches", { ...form, attempt: "earlier" });
    await s.until(() => Boolean(ha.control.resumeDiscovery), "held channel list");
    await s.api("cancel-pairing", { device: "home_assistant", attempt: "earlier" });
    ha.control.resumeDiscovery();
    await s.advance(500);
    await s.api("operation", { ticket: earlier.operation }, 409);
    assert.equal((await s.api("state")).connected.home_assistant, false);
    assert.deepEqual(drive.get("home_assistant.jsonc"), original);
    assert.deepEqual(ha.writes, []);
    console.log("A cancelled channel search left no ticket, assignment, USB change or service call.");
    const list = await s.operation("switches", form);
    assert.ok(list.choices["switch.first"]);
    assert.ok(!list.choices["sensor.private"]);
    assert.deepEqual(list.accessories, ["lamp"]);
    const links = {
        origin,
        attempt: "browser",
        switches: { sub_a: "switch.first", sub_b: "switch.second", lamp: "light.lamp" },
        lighting_scenes: { movie: "scene.movie" },
    };
    await s.api("check-links", { ...links, attempt: "earlier" }, 409);
    await s.api("cancel-pairing", { device: "home_assistant", attempt: "earlier" });
    ha.control.discoveryStatus = 503;
    const failed = await s.operation("check-links", links, 400);
    assert.ok(!JSON.stringify(failed).includes(token));
    delete ha.control.discoveryStatus;
    assert.equal((await s.api("state")).connected.home_assistant, false);
    const preview = await s.operation("check-links", links);
    assert.equal(preview.states.sub_b, "on");
    assert.deepEqual((await s.api("state")).profile.ha.switches, {}, "Draft appeared as saved");
    ha.control.holdDiscovery = true;
    const pending = await s.api("assign", links);
    await s.until(() => Boolean(ha.control.resumeDiscovery), "HA assignment check");
    await s.api("cancel-pairing", { device: "home_assistant", attempt: "earlier" });
    const held = await s.api("operation", { ticket: pending.operation });
    assert.equal(held.operation, pending.operation);
    await s.api("allow-pairing", { allow: false });
    ha.control.resumeDiscovery();
    await s.advance(1100);
    await s.api("operation", { ticket: pending.operation }, 409);
    assert.equal((await s.api("state")).connected.home_assistant, false);
    assert.equal(ha.writes.length, 0);
    await s.api("allow-pairing", { allow: true, password });
    await s.api("assign", links, 409);
    await s.operation("switches", form);
    console.log("HA preview recovered after 503. Closing setup retired the held assignment and its ticket.");
    const saved = await s.operation("assign", links);
    assert.equal(saved.connected.home_assistant, true);
    await s.api("assign", links, 409);
    const linked = await sample("sub_a", "off");
    assert.deepEqual(linked.profile.ha.switches, links.switches);
    assert.equal(linked.readings.home_assistant.sub_b.state, "on");
    await s.api("allow-pairing", { allow: false });
    const locked = await s.api("state");
    assert.equal(locked.profile, undefined);
    for (const id of Object.values(links.switches)) assert.ok(!JSON.stringify(locked).includes(id));
    await s.advance(1100);
    const reopened = await s.api("allow-pairing", { allow: true, password });
    assert.deepEqual(reopened.profile.ha.switches, links.switches);
    assert.equal(ha.writes.length, 0);
    assert.match(drive.get("home_assistant.jsonc").toString(), /switch.first/);
    for (const buf of [...drive.values(), s.flash.nvs]) assert.ok(!buf.includes(token));
    assert.ok(!JSON.stringify(saved).includes(token));
    console.log("HA enrollment and read-only preview passed. Token stays off the drive.");
    if (!process.argv.includes("--timing")) {
        // Both states stay the same. The second reply arrives much later,
        // so a dashboard-wide timestamp cannot describe both channels.
        ha.control.holdRead = "switch.second";
        await s.api("refresh", {});
        await s.until(() => ha.control.resume, "hold the second channel");
        await s.advance(350);
        ha.control.resume();
        delete ha.control.resume;
        let timing;
        for (let i = 0; i < 10; i++) {
            await s.advance(80);
            timing = (await s.api("state")).profile.ha.timing;
            if (timing?.sub_b?.read_ms >= 350) break;
        }
        assert.ok(timing?.sub_b?.read_ms >= 350, "Missing delayed B read");
        assert.ok(timing.sub_a.age_ms >= timing.sub_b.age_ms + 350, "B refreshed A's age");
        const failure = { id: "switch.first", status: 404, count: 0 };
        ha.control.failedRead = failure;
        await s.api("refresh", {});
        const missing = await sample("sub_a", "unavailable");
        assert.ok(failure.count > 0);
        assert.equal(missing.profile.ha.timing.sub_a, undefined);
        assert.ok(missing.profile.ha.timing.sub_b);
        delete ha.control.failedRead;
        await s.api("refresh", {});
        assert.ok((await sample("sub_a", "off")).profile.ha.timing.sub_a);
        assert.equal(ha.writes.length, 0);
        console.log("Separate channel times survived delayed B, unavailable A and recovery without a write.");
    }
    const targets = await s.operation("ir-destinations", {});
    assert.deepEqual(Object.keys(targets).sort(), ["infrared.wardrobe", "remote.hall"]);
    assert.equal(targets["remote.hall"].unavailable, true);
    await s.api("ir-commands", { entity_id: "remote.hall" }, 400);
    const emitter = { entity_id: "infrared.wardrobe" };
    for (const [reply, reason] of [
        [{ error: "denied" }, /cannot control/],
        [{ error: "not_emitter" }, /does not list/],
        [{ error: "no_pack" }, /No IR keys/],
        [{ entity_id: "infrared.other" }, /emitter/],
        [{ devices: { LG: ["Up", "bad/key"] } }, /key names/],
    ]) {
        ha.control.irCatalog = reply;
        const refused = await s.operation("ir-commands", emitter, 400);
        assert.match(refused.error, reason);
        assert.equal(refused.devices, undefined);
        assert.ok(!JSON.stringify(refused).includes("private-state"));
    }
    delete ha.control.irCatalog;
    if (!process.argv.includes("--timing")) {
        // Only the catalog request fails. The same account could still
        // read switches or turn on the lamp if the worker ignored it.
        for (const status of [401, 403, 429]) {
            const inventory = status === 401;
            const key = inventory ? "discoveryStatus" : "catalogStatus";
            ha.control[key] = status;
            const result = inventory
                ? await s.operation("ir-destinations", {}, 400)
                : await s.operation("ir-commands", emitter, 400);
            delete ha.control[key];
            assert.ok(!JSON.stringify(result).includes(token));
            const before = ha.control.attempts;
            await s.advance(3200);
            assert.equal(ha.control.attempts, before, "Automatic reads continued after catalog refusal");
            const { readings } = await s.api("state");
            if (status === 429) {
                assert.match(readings.home_assistant_notice, /rate limit/i);
                await s.api("refresh", {});
            } else {
                assert.match(readings.home_assistant.error, /access.*Refresh/i);
            }
            await s.operation("ir-commands", emitter, 400);
            await press(401, 233);
            await s.advance(600);
            assert.equal(ha.control.attempts, before, "Catalog refusal left the account active");
            if (status !== 429) await s.api("refresh", {});
            await s.until(() => ha.control.attempts > before, "fresh reads after catalog refusal", 7000);
            await sample("sub_a", "off");
            await sample("lamp", "off");
            assert.equal(ha.writes.length, 0);
        }
        console.log("Catalog access refusals and rate limits stopped the shared account without replay.");
    }
    const catalog = await s.operation("ir-commands", emitter);
    assert.deepEqual(catalog, {
        ...emitter,
        ha_version: "2026.12",
        unavailable: false,
        devices: { LG: ["Up", "Down"] },
    });
    assert.equal(ha.writes.length, 0);
    console.log("IR lookup distinguished access, emitter, pack and name errors. Recovery sent no key.");
    const menu = await s.api("remote-settings", {});
    const rc = menu.profiles.find((p) => p.id === "denon-rc1262");
    assert.ok(!rc.buttons.find((key) => key.id === "info").ir_protected);
    for (const id of protectedKeys) {
        const key = rc.buttons.find((item) => item.id === id);
        assert.equal(key.ir_protected, true, id);
        const center = (axis) =>
            Math.round(key.polygon.reduce((sum, p) => sum + p[axis], 0) / key.polygon.length);
        const { dial } = await s.api("state");
        const reply = await s.api("input", {
            version: dial.version,
            revision: dial.handsets.revision,
            handset: "receiver",
            x: center(0),
            y: center(1),
        });
        assert.equal(reply.dial.feedback.state, "blocked", id);
        assert.equal(reply.dial.feedback.text, "Requires API", id);
    }
    await s.advance(300);
    assert.equal(ha.writes.length, 0);
    console.log("RC-1262 protected keys blocked saved IR assignments without sending a command.");
    await lampTrial("ha-lamp");
    assert.deepEqual(ha.writes, [{ path: "/api/services/light/turn_on", data: { entity_id: "light.lamp" } }]);
    const lamp = ha.traffic.indexOf("write light.lamp");
    assert.deepEqual(ha.traffic.slice(lamp - 1, lamp + 2), [
        "read light.lamp",
        "write light.lamp",
        "read light.lamp",
    ]);
    await lampTrial("ha-unchanged");
    assert.equal(ha.writes.length, 1, "An already-on lamp received another write");
    const page = await s.api("state");
    await s.api("input", { version: page.dial.version, action: "dim", target: "lamp", brightness: 90 }, 400);
    assert.equal(ha.writes.length, 1, "An unsupported brightness request reached the fixture");
    await press(60, 233);
    await s.until(() => ha.writes.length >= 2, "movie scene", 2400);
    assert.equal(ha.writes[1].path, "/api/services/scene/turn_on");
    await s.advance(240);
    const { dial } = await s.api("state");
    await s.api("input", {
        version: dial.version,
        revision: dial.handsets.revision,
        handset: "tv",
        x: 240,
        y: 518,
    });
    await s.until(() => ha.writes.length >= 3, "IR key", 2400);
    assert.deepEqual(ha.writes[2], {
        path: "/api/services/puck_ir/send_command",
        data: { entity_id: "infrared.wardrobe", device: "LG", command: "Up" },
    });
    console.log("JSON lamp button, lighting scene and LG IR fallback passed.");
    await s.stop();
    const flash = s.flash;
    const file = "home_assistant.jsonc";
    drive.set(file, Buffer.from(drive.get(file).toString().replace("switch.first", "switch.spare")));
    drive.set("home_assistant_token_entry.json", Buffer.from(JSON.stringify({ version: 1, token })));
    ha.devices["switch.spare"] = "on";
    ha.devices["light.lamp"] = "off";
    await boot(flash);
    const changed = await sample("sub_a", "on");
    assert.deepEqual(changed.profile.ha.switches, { ...links.switches, sub_a: "switch.spare" });
    assert.equal(JSON.parse(drive.get("home_assistant_token_entry.json")).token, "");
    assert.equal(ha.writes.length, 3);
    console.log("USB replacement and reboot used the same assignment map with no service calls.");
    await sample("lamp", "off");
    ha.control.loseReply = "light.lamp";
    await lampTrial("ha-lost");
    assert.equal(ha.writes.length, 4, "A lost reply replayed a switch whose state already matched");
    ha.devices["light.lamp"] = "off";
    await s.api("refresh", {});
    await sample("lamp", "off");
    ha.control.holdRead = "light.lamp";
    await press(401, 233);
    await s.until(() => ha.control.resume, "targeted check");
    const forgetFirst = { device: "home_assistant", revision: (await s.api("state")).guide.revision };
    const forgotten = await s.api("forget", forgetFirst);
    assert.equal(forgotten.connected.home_assistant, false);
    ha.control.resume();
    await s.advance(700);
    assert.equal(ha.writes.length, 4, "Retired assignment caused a write");
    assert.equal((await s.api("state")).connected.home_assistant, false);
    await s.operation("switches", form);
    await s.operation("assign", links);
    await sample("sub_a", "off");
    assert.equal(ha.writes.length, 4, "Reassigned roles replayed a pending command");
    await s.api("forget", forgetFirst, 409);
    assert.equal((await s.api("state")).connected.home_assistant, true);
    if (process.argv.includes("--timing")) {
        for (let i = 0; i < 8; ++i) {
            // The independent peer changes the lamp between approved presses.
            // Require a new public observation before starting the timer.
            ha.devices["light.lamp"] = "off";
            await s.api("refresh", {});
            await sample("lamp", "off");
            await lampTrial("ha-warm");
            assert.deepEqual(ha.writes.at(-1), ha.writes[0]);
        }
    }
    if (!process.argv.includes("--timing")) {
        await sample("lamp", "off");
        for (const status of [429, 403]) {
            const before = ha.writes.length;
            const failure = { status };
            ha.control.refuseWrite = failure;
            await press(401, 233);
            await s.until(() => failure.attempts, "HA command " + status, 4000);
            delete ha.control.refuseWrite;
            await s.advance(1000);
            const rejected = (await s.api("state")).readings;
            if (status === 429) {
                assert.match(rejected.home_assistant_notice, /rate limit/i);
                await s.api("refresh", {});
                await s.advance(4600);
            } else {
                assert.match(rejected.home_assistant.error, /access.*Refresh/i);
                await s.advance(10000);
            }
            assert.equal(
                ha.control.attempts,
                failure.attempts,
                "A refused command triggered another request",
            );
            assert.equal(ha.devices["light.lamp"], "off");
            if (status === 403) await s.api("refresh", {});
            await s.until(() => ha.control.attempts > failure.attempts, "HA polling again", 8000);
            await sample("lamp", "off");
            await s.advance(1500);
            assert.equal(ha.writes.length, before + 1, "Rejected switch command was repeated");
        }
        console.log(
            "Service rate limit and credential refusal respected. No immediate read or repeated write.",
        );
        // Let the targeted read finish, then revoke the assignment while
        // the separate service connection is still opening on the P4.
        const before = ha.writes.length;
        const revision = (await s.api("state")).guide.revision;
        delete ha.control.resume;
        ha.control.holdRead = "light.lamp";
        await press(401, 233);
        await s.until(() => ha.control.resume, "final lamp check");
        const gate = s.holdConnect(8123);
        ha.control.closeRead = "light.lamp";
        ha.control.resume();
        await s.until(gate.held, "new service connection");
        const removed = await s.api("forget", { device: "home_assistant", revision });
        assert.equal(removed.connected.home_assistant, false);
        gate.release();
        await s.advance(1400);
        assert.equal(ha.writes.length, before, "Removed account still switched a light after connecting");
        assert.equal(ha.devices["light.lamp"], "off");
        console.log("Removing the account during reconnect stopped the pending lamp command.");
    }
    assert.ok(!s.board.serial.includes(token));
    console.log("Targeted reads, lost replies, retired accounts and fresh assignments passed.");
    process.exit(0);
} catch (e) {
    console.error(e.message, s?.board.serial.slice(-900), ha.reads.length, ha.writes.length);
    process.exit(1);
}

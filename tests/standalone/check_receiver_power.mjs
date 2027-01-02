// Guarded main-zone power changes on isolated equipment. The fixture
// supplies an external TV state so the guest never needs a CEC assumption.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { television } from "./tv.mjs";
import { receiver } from "./receiver.mjs";
import { assistant, token } from "./assistant.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const ha = await assistant();
const { state } = denon;
state.zone2 = true;
const endpoints = {
    "192.0.2.10:8080": denon.target,
    "192.0.2.20:3001": tv.target,
    "192.0.2.12:8123": ha.target,
};
const drive = new Map();
const scenes = JSON.parse(readFileSync(new URL("../../src/defaults/scenes.json", import.meta.url)));
for (const row of scenes) delete row.audio;
drive.set("scenes.jsonc", Buffer.from(JSON.stringify(scenes)));
const room = await openRoom(folder, image, { drive, route: (host, port) => endpoints[host + ":" + port] });
const { api, operation, advance, board, chip, until } = room;
const elapsed = () => Math.trunc(chip.emulated_us() / 1000);
const events = [];
const standby = "/goform/formiPhoneAppPower.xml?1+PowerStandby";
const wake = "/goform/formiPhoneAppPower.xml?1+PowerOn";
const disc = "/goform/formiPhoneAppDirect.xml?SIBD";
const drops = [];
let loseNext;
const startup = [];
let override = false;
let changed = false;
let holdStandby = false;
const bothOff = () => ha.devices["switch.first"] === "off" && ha.devices["switch.second"] === "off";
state.trace = (phase, path) => {
    if (phase === "drop") {
        drops.push(path);
        state.dropReply = false;
        if (path === wake) {
            // Advance on reads so a slower poll cannot skip the empty source.
            startup.push([false, ""], [true, ""], [true, "MPLAY"]);
            loseNext = disc;
        }
    }
    if (phase !== "body") return;
    if (path === loseNext) {
        loseNext = undefined;
        state.dropReply = true;
    }
    if (startup.length && path === "/goform/AppCommand.xml") {
        [state.on, state.input] = startup.shift();
        events.push([elapsed(), "startup", state.on, state.input]);
    }
    if (path === "/goform/Deviceinfo.xml" && override && bothOff()) {
        // The direct client starts a fresh session for the final check.
        override = false;
        changed = true;
        state.input = "MPLAY";
        events.push([elapsed(), "remote input"]);
    }
    if (path === "/goform/Deviceinfo.xml" && holdStandby && bothOff()) {
        holdStandby = false;
        state.hold = true;
        events.push([elapsed(), "hold standby"]);
    }
    if (path.includes("formiPhone")) events.push([elapsed(), path, bothOff()]);
};
ha.control.trace = (phase) => {
    if (phase === "ack") events.push([elapsed(), ha.writes.at(-1).path, ha.writes.at(-1).data.entity_id]);
};

async function observe(label, match, ms = 18000) {
    const deadline = elapsed() + ms;
    let view;
    do {
        view = await api("state");
        if (match(view)) return view;
        await advance(270);
    } while (elapsed() < deadline);
    console.error(view.dial.scene, view.dial.output.slice(-4));
    throw Error("Missing " + label);
}
async function confirmed(id) {
    return await observe(id, (v) => v.dial.scene?.state === "confirmed" && v.dial.scene.id === id, 24000);
}
async function interruptStandby(slot, reconnect = false) {
    const name = "switch." + slot;
    const first = slot === "first";
    holdStandby = true;
    await select(233, 233);
    await until(() => Boolean(state.resume), "standby guard");
    let gate;
    if (reconnect) {
        // Close both the zone and final identity replies. Delay only
        // the next handshake, when the GET would change receiver power.
        state.afterClose = () => {
            gate = room.holdConnect(8080);
        };
        releaseReceiver();
        await until(() => gate?.held(), "standby reconnect");
    }
    const held = elapsed();
    ha.devices[name] = "on";
    if (first) ha.control.holdRead = "switch.second";
    await api("refresh", {});
    if (first) {
        // HA already answered the first read. The room has no complete
        // snapshot yet, and must not have to wait for the second reply.
        await until(() => Boolean(ha.control.resume), "second outlet read", 1200);
        events.push([elapsed(), "first on, second pending"]);
    } else {
        const conflict = await observe(
            "second outlet back on",
            (v) => v.readings.home_assistant?.sub_b?.state === "on",
            1200,
        );
        assert.equal(conflict.dial.scene?.state, "pending");
        events.push([elapsed(), "second reported on"]);
    }
    assert.ok(elapsed() - held < 1200, "The receiver preflight must still be live");
    if (reconnect) gate.release();
    else releaseReceiver();
    const stopped = await observe(
        "standby veto",
        (v) => state.writes.length > 0 || v.dial.scene?.state === "blocked",
        2000,
    );
    assert.deepEqual(state.writes, [], "Protected outlet returned during receiver preflight");
    const role = first ? "Plug A" : "Plug B";
    assert.equal(stopped.dial.scene.reason, "Check " + role);
    assert.equal(stopped.sceneResults[0].step, role);
    assert.equal(stopped.sceneResults[0].reason, "Power command withheld");
    assert.equal(stopped.sceneResults[0].unconfirmed, undefined);
    assert.equal(ha.writes.length, 2);
    if (first) {
        ha.control.resume();
        delete ha.control.resume;
        await observe("first outlet back on", (v) => v.readings.home_assistant?.sub_a?.state === "on");
    }
    ha.devices[name] = "off";
    await api("refresh", {});
    await observe(
        "both outlets off again",
        (v) =>
            v.readings.home_assistant?.sub_a?.state === "off" &&
            v.readings.home_assistant?.sub_b?.state === "off",
    );
    await advance(4100);
    assert.deepEqual(state.writes, []);
}
function releaseReceiver() {
    state.hold = false;
    state.resume();
    delete state.resume;
}
async function select(x, y) {
    const { dial } = await api("dial");
    const page =
        dial.page === "scenes" ? dial : (await api("input", { version: dial.version, page: "scenes" })).dial;
    await api("input", { version: page.version, gesture: "touch " + x + " " + y + " " + x + " " + y });
    await advance(260);
}
try {
    ha.devices["switch.first"] = "on";
    await until(() => board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    await operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await operation("denon", { host: "192.0.2.10", model: state.model });
    const auth = { origin: "http://192.0.2.12:8123", attempt: "testing", allow_http: true, token };
    await operation("switches", auth);
    const links = {
        origin: auth.origin,
        attempt: auth.attempt,
        switches: { sub_a: "switch.first", sub_b: "switch.second" },
    };
    await operation("check-links", links);
    await operation("assign", links);
    tv.reportPower(false);
    await observe(
        "starting observations",
        (v) =>
            v.readings.denon?.on &&
            v.readings.tv?.on === false &&
            v.readings.home_assistant?.sub_a?.state === "on" &&
            v.readings.home_assistant?.sub_b?.state === "on",
    );
    override = true;
    await select(233, 233);
    const final = await observe(
        "manual override",
        (v) =>
            changed &&
            (state.writes.includes(standby) ||
                v.dial.scene?.state === "blocked" ||
                v.dial.scene?.state === "confirmed" ||
                !v.dial.scene),
    );
    assert.ok(changed);
    assert.ok(!state.writes.includes(standby), "A remote change during the last read must block standby");
    assert.equal(final.dial.scene?.state, "blocked");
    assert.equal(final.dial.scene.reason, "Not sent");
    assert.equal(final.sceneResults[0].reason, "Command not sent");
    assert.equal(final.sceneResults[0].step, "Denon");
    assert.equal(final.sceneResults[0].unconfirmed, undefined);
    await advance(5200);
    assert.deepEqual(state.writes, []);
    assert.ok(bothOff());
    assert.equal(ha.writes.length, 2);
    console.log("The manual input change cancelled standby and no automatic retry followed.");
    await interruptStandby("second");
    await interruptStandby("first");
    await interruptStandby("second", true);
    console.log("A changed outlet during the last handshake stopped the standby GET.");
    console.log("Both protected outlets can revoke standby, even during an unfinished HA poll.");
    loseNext = standby;
    holdStandby = true;
    await select(233, 233);
    await until(() => Boolean(state.resume), "unchanged guard");
    const start = ha.traffic.length;
    await api("refresh", {});
    await until(() => ha.traffic.slice(start).includes("read switch.second"), "unchanged outlet check", 1200);
    await advance(80);
    releaseReceiver();
    const off = await confirmed("off");
    assert.equal(off.readings.denon.on, false);
    assert.deepEqual(drops, [standby]);
    assert.deepEqual(state.writes, [standby]);
    const sleepEvent = events.find((e) => e[1] === standby);
    assert.ok(sleepEvent[2] && sleepEvent[0] - events[1][0] >= 3000);
    await select(233, 233);
    await advance(1400);
    await confirmed("off");
    assert.equal(ha.writes.length, 2);
    assert.deepEqual(state.writes, [standby]);
    console.log("A fresh read confirmed a lost standby reply. Repeating All off sent no command.");
    tv.reportPower(true);
    await observe("TV wake", (v) => v.readings.tv?.on === true);
    await select(336, 125);
    const on = await confirmed("shield");
    assert.equal(on.readings.denon.on, true);
    assert.deepEqual(state.writes, [standby, wake]);
    assert.equal(ha.writes.length, 4);
    const wakeEvent = events.find((e) => e[1] === wake);
    assert.ok(wakeEvent[2] && events.at(-2)[0] - wakeEvent[0] >= 3000);
    await select(336, 125);
    await advance(1400);
    await confirmed("shield");
    assert.deepEqual(state.writes, [standby, wake]);
    assert.equal(ha.writes.length, 4);
    console.log("Wake respected both outlet guards and repeating Shield sent no power or input command.");
    await select(127, 127);
    await confirmed("disc");
    assert.equal(ha.writes.length, 4);
    assert.deepEqual(state.writes, [standby, wake, disc]);
    assert.equal(state.input, "BD");
    console.log("Disc only changed the input.");

    // Now wake to a different main-zone source. Zone 2 reports ON and BD
    // throughout. Neither that nor a bare main-zone ON authorizes SIBD.
    tv.reportPower(false);
    await observe("TV standby", (v) => v.readings.tv?.on === false);
    await select(233, 233);
    const asleep = await confirmed("off");
    assert.equal(asleep.readings.denon.on, false);
    assert.ok(bothOff());
    tv.reportPower(true);
    await observe("TV on", (v) => v.readings.tv?.on === true);
    const offset = events.length;
    loseNext = wake;
    await select(127, 127);
    const restored = await confirmed("disc");
    const zone = restored.readings.denon;
    assert.equal(zone.on, true);
    assert.equal(zone.input, "BD");
    assert.equal(zone.db, -45);
    assert.equal(zone.muted, false);
    assert.equal(ha.writes.length, 8);
    assert.deepEqual(drops, [standby, wake, disc]);
    const log = events.slice(offset);
    assert.deepEqual(
        log.map((e) => e[1]),
        [
            wake,
            "startup",
            "startup",
            "startup",
            disc,
            "/api/services/switch/turn_on",
            "/api/services/switch/turn_on",
        ],
    );
    const [power, , , ready, source, firstPlug] = log;
    assert.ok(power[2] && source[2]);
    assert.equal(ready[3], "MPLAY");
    assert.ok(firstPlug[0] - power[0] >= 3000);
    // The board must also have seen the loss, even if readback succeeded.
    const report = await api("recovery");
    const worker = report.workers.find((w) => w.worker === "denon");
    assert.equal(worker.uncertain, drops.length);
    await select(127, 127);
    await advance(1400);
    await confirmed("disc");
    assert.deepEqual(state.writes, [standby, wake, disc, standby, wake, disc]);
    assert.equal(ha.writes.length, 8);
    console.log(
        "Lost wake and input replies. Main source ready after",
        ready[0] - power[0],
        "ms, selected after",
        source[0] - power[0],
        "ms. Repeating Disc sent nothing.",
        events,
    );
    process.exit(0);
} catch (error) {
    console.error(error.message, events, state.writes, board.serial.slice(-560));
    process.exit(1);
}

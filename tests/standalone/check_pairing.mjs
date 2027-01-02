// Rehearse PAIR-04 with a previously enrolled LG and no equipment commands.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { node, roomElements } from "../../modules/local_admin/tests/room_dom.mjs";
import { openRoom, password } from "./board.mjs";
import { inspect, outage } from "./outage.mjs";
import { shield } from "./shield.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key, playerCert, playerKey] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const events = [];
const player = await shield(
    { cert: readFileSync(playerCert), key: readFileSync(playerKey) },
    { observe: (event) => events.push(event) },
);
const remote = outage(player.remote.server);
const host = "192.0.2.15";
const peers = {
    "192.0.2.20:3001": tv.target,
    [host + ":6466"]: player.remote.target,
    [host + ":6467"]: player.pairing.target,
};
const route = (ip, port) => peers[ip + ":" + port];
let room;

async function boot() {
    const saved = room?.flash;
    await room?.stop();
    room = await openRoom(folder, image, { saved, route });
    await room.until(() => room.board.serial.includes("Webmin ready"), "Webmin startup");
    await room.api("login", { password });
}

async function unlock() {
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
}

// Replay the guest's actual states through the status rows it serves to a phone.
async function checkDisplay(offline, recovered) {
    const html = (await room.http("/")).content.toString();
    const build = html.match(/data-build="([0-9a-f]+)"/)[1];
    const scripts = (await room.http("/room.js?v=" + build)).content.toString();
    const readings = scripts
        .split(/\r?\n;\r?\n/)
        .find((source) => source.includes("function presentReadings("));
    assert.ok(readings);
    const dom = roomElements();
    const display = runInNewContext(readings + "\n;presentReadings", {
        ...dom,
        document: { createElement: node },
        presentRecording() {},
    });
    display(offline);
    assert.match(dom.el("tvDetail").textContent, /HDMI_2/);
    assert.doesNotMatch(dom.el("shieldDetail").textContent, /org\.app|org\.new/);
    display(recovered);
    assert.match(dom.el("tvDetail").textContent, /HDMI_2/);
    assert.match(dom.el("shieldDetail").textContent, /org\.new/);
}

function quiet() {
    assert.equal(tv.log.approvals, 1);
    assert.deepEqual(tv.log.keys, []);
    for (const uri of tv.log.requests) assert.match(uri, /\/get[A-Z]/);
    assert.deepEqual(
        events.filter((event) => !["resume", "heartbeat"].includes(event)),
        ["prompt", "prompt", "approve"],
    );
}

try {
    await boot();
    await unlock();
    await room.operation("tv", { host: "192.0.2.20", attempt: "lg" });
    const firstInput = (v) => v.readings.tv?.input_id === "HDMI_1";
    await inspect(room, "initial LG input", firstInput);
    const resumes = tv.log.resumptions;
    await boot();
    await inspect(room, "saved LG input", firstInput);
    assert.ok(tv.log.resumptions > resumes);
    await unlock();

    const first = { host, attempt: "first-code" };
    const next = { host, attempt: "new-code" };
    await room.operation("shield-start", first);
    const oldCode = player.code;
    assert.ok(oldCode);
    await room.api("cancel-pairing", { device: "shield", attempt: first.attempt });
    await room.operation("shield-start", next);
    assert.ok(player.code && player.code !== oldCode);
    // Late submissions from the first form cannot consume the new prompt.
    await room.operation("shield", { ...first, code: oldCode }, 400);
    assert.equal(player.paired, false);
    await room.operation("shield", { ...next, code: player.code });
    await room.api("allow-pairing", { allow: false });
    await inspect(room, "LG and Shield", (v) => firstInput(v) && v.readings.shield?.app_id === "org.app");
    quiet();
    console.log("Saved LG key survived Shield cancellation, late submission and fresh enrollment.");

    const prior = tv.log.resumptions;
    const sessions = player.state.sessions;
    await remote.stop();
    player.state.original = false;
    tv.reportApp("com.webos.app.hdmi2");
    await boot();
    const offline = await inspect(room, "new LG input", (v) => v.readings.tv?.input_id === "HDMI_2");
    assert.ok(tv.log.resumptions > prior);
    assert.equal(offline.connected.shield, true);
    assert.equal(offline.readings.shield?.app_id, undefined);
    assert.equal(offline.pairing, false);
    await remote.start();
    const recovered = await inspect(
        room,
        "new Shield app",
        (v) => v.readings.shield?.app_id === "org.new",
        25000,
    );
    assert.ok(player.state.sessions > sessions);
    assert.equal(recovered.readings.tv.input_id, "HDMI_2");
    assert.equal(recovered.readings.tv.app_id, "com.webos.app.hdmi2");
    assert.equal(recovered.pairing, false);
    await checkDisplay(offline, recovered);
    quiet();
    console.log("Both links resumed with fresh readings. No repeated pairing, text or remote keys.");
    process.exit(0);
} catch (error) {
    console.error(error, room?.board.serial.slice(-1000));
    process.exit(1);
}

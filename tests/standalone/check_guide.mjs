// Exercise the first login, partial work and return visits through the
// product HTTPS session. Every equipment fixture records attempted writes.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import "../../modules/local_admin/tests/check_guide.mjs";
import { openRoom, password } from "./board.mjs";
import { television } from "./tv.mjs";
import { receiver } from "./receiver.mjs";
import { assistant, token } from "./assistant.mjs";
const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver(),
    ha = await assistant();
const drive = new Map();
let room,
    settingsWrites = 0;
const selected = { denon: true, tv: true, shield: false, home_assistant: true };
const endpoints = {
    "192.0.2.10:8080": denon.target,
    "192.0.2.20:3001": tv.target,
    "192.0.2.12:8123": ha.target,
};
const route = (host, port) => endpoints[host + ":" + port];
const guide = (action, revision, choices = selected, code = 200) =>
    room.api("guide", { action, revision, selected: choices }, code);
const state = () => room.api("state");
const plan = async () => (await state()).guide;
const check = async () => guide("check", (await plan()).revision);
async function boot(lease) {
    const saved = room?.flash;
    await room?.stop();
    room = await openRoom(folder, image, {
        saved,
        drive,
        lease,
        route,
        acceptWrite() {
            ++settingsWrites;
            return true;
        },
    });
    await room.until(() => room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
}
async function unlock() {
    await room.advance(1100);
    return (await room.api("allow-pairing", { allow: true, password })).guide;
}
function quiet() {
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(ha.writes, []);
    for (const request of tv.log.requests) {
        assert.match(
            request,
            /\/(getPointerInputSocket|getPowerState|getForegroundAppInfo|getExternalInputList|getSystemInfo|getSoundOutput|getSystemSettings)$/,
        );
    }
    assert.deepEqual(tv.log.keys, []);
}
async function reporting(...names) {
    for (let i = 0; i < 40; i++) {
        const status = (await plan()).devices;
        if (names.every((name) => status[name] === "reporting")) return;
        await room.advance(160);
    }
    throw Error("No fresh reading for " + names.join(", ") + " " + JSON.stringify(await plan()));
}
try {
    await boot();
    assert.deepEqual(await plan(), { mode: "start" });
    assert.ok(Object.values((await state()).health.devices).every((value) => value === "missing"));
    await guide("check", "", selected, 403);
    const initial = await unlock();
    assert.ok(Object.values(initial.selected).every((value) => !value));
    assert.ok(Object.values(initial.devices).every((value) => value === "missing"));
    await guide("plan", initial.revision, { ...selected, token }, 400);
    await guide("finish", initial.revision, selected, 409);
    const saved = await guide("plan", initial.revision);
    assert.equal(saved.guide.mode, "resume");
    assert.deepEqual(saved.guide.selected, selected);
    await guide("plan", initial.revision, selected, 409);
    const fresh = await check();
    assert.ok(fresh.scenes.some((s) => s.receiver && s.tv));
    assert.ok(fresh.switches.some((s) => s.state === "unassigned"));
    assert.equal(denon.state.reads, 0);
    assert.equal(tv.log.approvals, 0);
    assert.equal(ha.reads.length, 0);
    quiet();
    console.log("Passed empty room, setup authorization and safe selection.");

    tv.denyApproval(true);
    await room.operation("tv", { host: "192.0.2.20", attempt: "declined" }, 400);
    assert.equal((await plan()).devices.tv, "missing");
    tv.denyApproval(false);
    await room.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    await reporting("denon");
    const partial = await plan();
    assert.equal(partial.devices.tv, "missing");
    assert.equal((await state()).volumeLimit.db, null);
    await boot();
    assert.deepEqual(await plan(), { mode: "resume" });
    const resumed = await unlock();
    assert.deepEqual(resumed.selected, selected);
    assert.equal(resumed.devices.shield, "missing");
    await reporting("denon");
    await room.operation("tv", { host: "192.0.2.20", attempt: "allowed" });
    const origin = "http://192.0.2.12:8123";
    const attempt = "wizard";
    await room.operation("switches", { origin, attempt, allow_http: true, token });
    const links = { origin, attempt, switches: { sub_a: "switch.first", sub_b: "switch.second" } };
    await room.operation("check-links", links);
    await room.operation("assign", links);
    await reporting("denon", "tv", "home_assistant");
    const volume = (await state()).volumeLimit;
    await room.api("volume-limit", { previous: volume, db: -30 });
    const assignment = await check();
    // A receiver may retire its idle HTTP connection during setup. The
    // first user-initiated read must check the model and return the list.
    const identifications = denon.state.identifications;
    denon.server.closeIdleConnections();
    await room.advance(30);
    const inputs = await room.operation("scene-inputs", {});
    assert.ok(denon.state.identifications > identifications);
    assert.equal(assignment.scenes.length, inputs.scenes.length + 1);
    for (const row of assignment.scenes.filter((s) => s.input))
        assert.equal(row.label, inputs.scenes[row.inputRow].label);
    assert.ok(assignment.switches.filter((s) => ["off", "on"].includes(s.state)).length >= 2);
    assert.ok(assignment.scenes.every((s) => !s.receiver && !s.tv));
    for (const secret of [token, "fixture-key", origin, "switch.first", "192.0.2.10", password])
        assert.ok(!JSON.stringify(assignment).includes(secret));
    assert.equal((await state()).volumeLimit.db, -30);
    quiet();
    console.log("Passed rejected pairing, restart, assignments, volume and actual receiver input reads.");

    await room.api("watch", { active: false });
    assert.equal((await check()).devices.denon, "paused");
    assert.equal((await state()).health.devices.denon, "paused");
    await room.api("watch", { active: true });
    await reporting("denon", "tv", "home_assistant");
    const seen = await plan();
    await guide("finish", seen.revision, { ...selected, tv: false }, 409);
    await guide("finish", seen.revision);
    await room.api("allow-pairing", { allow: false });
    assert.deepEqual(await plan(), { mode: "available" });
    const live = (await state()).health;
    assert.deepEqual(live.devices, seen.devices);
    assert.deepEqual(
        live.switches,
        assignment.switches.map(({ label, state }) => ({ label, state })),
    );
    for (const secret of [token, "fixture-key", origin, "switch.first", "192.0.2.10", password])
        assert.ok(!JSON.stringify(live).includes(secret));
    await guide("check", seen.revision, selected, 403);
    // A signed-in reader can inspect one route with setup locked.
    const writes = settingsWrites;
    quiet();
    const disc = await room.api("scene-preview/1");
    assert.equal(disc.route.input, "Blu-ray");
    assert.equal(disc.route.player, "disc");
    assert.equal(disc.route.receiver, "on");
    assert.deepEqual(
        disc.route.switches.map((task) => [task.slot, task.on]),
        [
            [0, true],
            [1, true],
        ],
    );
    const list = await room.operation("scene-inputs", {});
    assert.ok(list.scenes[0].reported.source);
    for (const secret of [token, origin, "switch.first", password])
        assert.ok(!JSON.stringify([disc.route, list]).includes(secret));
    const afterRead = await state();
    assert.equal(afterRead.pairing, false);
    assert.equal(afterRead.sceneRevision, disc.revision);
    assert.equal(settingsWrites, writes);
    quiet();
    console.log("Wiring review and input list left settings and equipment unchanged.");
    // Use the controls snapshot after leaving setup, as the dashboard does.
    await room.advance(450);
    const { dial } = await room.api("dial");
    await room.api("input", { page: "scenes", version: dial.version });
    assert.equal((await state()).dial.page, "scenes");
    quiet();

    await boot({ ip: "192.0.2.129", gateway: "192.0.2.130", prefix: 25 });
    const moved = await unlock();
    assert.equal(moved.mode, "available");
    assert.deepEqual((await state()).health.devices, moved.devices);
    assert.equal(moved.devices.denon, "network");
    assert.equal(moved.devices.tv, "network");
    assert.equal(moved.devices.home_assistant, "blocked");
    const offline = await check();
    assert.ok(offline.scenes.some((s) => s.receiver && s.tv));
    assert.ok(offline.switches.every((s) => s.state === "blocked"));
    await boot();
    const again = await unlock();
    assert.equal(again.mode, "available");
    await reporting("denon", "tv", "home_assistant");
    const omitted = Object.fromEntries(Object.keys(selected).map((k) => [k, false]));
    const skipped = await guide("plan", (await plan()).revision, omitted);
    await guide("finish", skipped.guide.revision, omitted);
    const after = await state();
    assert.equal(after.guide.mode, "available");
    assert.equal(after.connected.denon, true);
    assert.equal(after.connected.tv, true);
    assert.equal(after.volumeLimit.db, -30);
    const stale = { device: "denon", revision: after.guide.revision };
    await room.api("allow-pairing", { allow: false });
    await room.api("forget", stale, 403);
    const reopened = await unlock();
    assert.notEqual(reopened.revision, stale.revision);
    await room.api("forget", stale, 409);
    assert.equal((await state()).volumeLimit.db, -30);
    quiet();
    console.log("Passed paused reads, changed subnet, optional return, skip and ordinary controls.");
} catch (error) {
    console.error(room?.board.serial.slice(-1000));
    throw error;
} finally {
    await room?.stop();
}
process.exit(0);

// Public editor and backup via the installed listener. Only a contact
// delivered to the guest display can accept an outstanding change.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
const denon = await receiver();
const host = "192.0.2.10";
const route = (address, port) => (address === host && port === 8080 ? denon.target : null);
let room;
async function boot(saved) {
    room = await openRoom(folder, image, { saved, drive, route });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "Webmin");
    await room.api("login", { password });
}

const config = (form, status = 200) => room.api("configuration", form, status);
const open = (section, status) => config({ section, action: "open" }, status);
const unlock = async (request = room.api) => {
    await room.advance(1100);
    await request("allow-pairing", { allow: true, password });
};
async function tap(save) {
    room.board.pointer({ x: save ? 316 : 150, y: 350 });
    room.board.pointer(null);
    await room.advance(580);
}

let next = 0;
function change(section, revision, value) {
    const request = "settingsTest" + ++next;
    const draft = typeof value === "string" ? value : JSON.stringify(value);
    const send = (action, status) => config({ section, revision, request, draft, action }, status);
    return {
        request,
        preview: (status) => send("preview", status),
        async review(status = 200) {
            const data = await send("review", status);
            if (status !== 200) return;
            assert.equal(data.request, request);
            assert.equal(data.state, "waiting");
            assert.match(data.code, /^\d{6}$/);
            assert.ok(data.seconds > 0 && data.seconds <= 120);
            assert.ok(data.changes.includes(section) || section === "restore");
        },
        status: (status) => config({ request, action: "status" }, status),
        cancel: () => config({ request, action: "cancel" }),
        async accept() {
            await this.review();
            await tap(true);
            assert.equal((await this.status()).state, "saved", section);
            // Losing the reply and asking again must not activate anything.
            assert.equal((await this.status()).state, "saved");
            assert.equal((await this.cancel()).state, "saved");
        },
    };
}

async function restoreWithReceiver(backup) {
    const before = (await room.operation("denon", { host, model: denon.state.model })).volumeLimit;
    assert.equal(before.db, null);
    const allowed = await room.api("volume-limit", { previous: before, db: -40 });
    assert.equal(allowed.volumeLimit.db, -40);
    const exported = await open("backup");
    assert.equal(exported.data.wheel.volume_ceiling_db, null);
    assert.ok(!JSON.stringify(exported.data).includes(host));
    const forgedLimit = structuredClone(exported.data);
    forgedLimit.wheel.volume_ceiling_db = -5;
    await change("restore", exported.revision, forgedLimit).review(400);
    const current = await open("room");
    assert.equal(current.data.room.volume_ceiling_db, -40);
    await change("room", current.revision, { ...current.data.room, volume_ceiling_db: -5 }).preview(400);
    assert.equal((await room.api("state")).volumeLimit.db, -40);
    // Returning to the original "off" value must not revive an old form.
    await change("restore", exported.revision, backup).accept();
    const after = (await room.api("state")).volumeLimit;
    assert.equal(after.db, null);
    assert.equal(after.host, before.host);
    assert.equal(after.model, before.model);
    await room.api("volume-limit", { previous: before, db: -20 }, 409);
    assert.equal((await room.api("state")).volumeLimit.db, null);
    await room.api("allow-pairing", { allow: false });
    await unlock();
    await room.api("volume-limit", { previous: after, db: -30 }, 409);
    const reads = denon.state.reads;
    const flash = room.flash;
    await room.stop();
    await boot(flash);
    await unlock();
    assert.equal((await room.api("state")).volumeLimit.db, null);
    await room.until(() => denon.state.reads > reads, "receiver resumed");
    await room.advance(450);
    const fresh = await room.api("state");
    assert.equal(fresh.readings.denon.db, -45);
    await room.api("input", { page: "home", version: fresh.dial.version });
    room.board.turn(1);
    await room.advance(1650);
    assert.deepEqual(denon.state.writes, []);
    const active = await room.api("volume-limit", { previous: fresh.volumeLimit, db: -45 });
    assert.equal(active.volumeLimit.db, -45);
    room.board.turn(-1);
    await room.until(() => denon.state.writes.length === 1, "newly authorized turn");
    assert.equal(denon.state.db, -45.5);
    console.log(
        "A rejected draft kept the limit. Restore cleared it, rejected the earlier form and kept volume disabled after reboot.",
    );
}

try {
    await boot();
    await open("display", 403);
    await open("backup", 403);
    await unlock();
    const { data: original, revision: firstWindow } = await open("backup");
    assert.equal((await room.api("state")).setupRevision, firstWindow);
    const pendingBackup = structuredClone(original);
    pendingBackup.wheel.display.dark_after_seconds = 180;
    const prior = change("restore", firstWindow, pendingBackup);
    assert.match((await prior.preview()).changes, /display/);
    await prior.review();
    const locked = await room.api("allow-pairing", { allow: false });
    assert.equal(locked.setupRevision, undefined);
    await prior.status(403);
    await unlock();
    const current = await open("backup");
    assert.notEqual(current.revision, firstWindow);
    assert.equal((await room.api("state")).setupRevision, current.revision);
    await prior.status(409);
    await prior.review(409);
    assert.deepEqual(current.data, original);
    console.log("Locking setup retired a pending restore without changing the saved settings.");
    assert.equal(original.format, "media-puck-settings-v1");
    assert.equal(original.wheel.volume_ceiling_db, null);
    assert.ok(!JSON.stringify(original).includes(password));
    assert.doesNotMatch(JSON.stringify(original), /Puck fixture|PRIVATE KEY|BEGIN CERTIFICATE|access_token/i);
    const second = room.browser();
    await room.advance(1100);
    await second("login", { password });
    assert.equal((await second("state")).setupRevision, undefined);
    const { data, revision } = await open("display");
    assert.equal(data.dark_after_seconds, 60);
    const stale = change("display", revision, { ...data, dark_after_seconds: 120 });
    const before = await room.api("dial");
    await change("display", revision, { ...data, dark_after_seconds: 0 }).preview(400);
    const rendered = await stale.preview();
    assert.ok(rendered.Settings.length > 0);
    assert.equal((await open("display")).revision, revision);
    assert.equal((await room.api("dial")).dial.version, before.dial.version);
    await stale.review();
    await second("configuration", { action: "status", request: stale.request }, 403);
    const dial = (await room.api("state")).dial;
    await room.api("input", { version: dial.version, gesture: "touch 316 350 316 350" }, 409);
    await room.api("buttons", {}, 409);
    await second("input", { version: dial.version, page: "home" }, 409);
    await config({ request: "somethingElse", action: "cancel" }, 409);
    assert.equal((await stale.status()).state, "waiting");
    await tap(false);
    assert.equal((await stale.status()).state, "cancelled");
    assert.equal((await open("display")).data.dark_after_seconds, 60);
    const cancelled = change("display", revision, { ...data, dark_after_seconds: 180 });
    await cancelled.review();
    assert.equal((await cancelled.cancel()).state, "cancelled");

    const edit = change("display", revision, { ...data, dark_after_seconds: 120 });
    await edit.accept();
    assert.notEqual((await room.api("state")).setupRevision, revision);
    await stale.review(409);
    assert.equal((await open("display")).data.dark_after_seconds, 120);
    assert.match(drive.get("display.jsonc").toString(), /"dark_after_seconds": 120\b/);
    const scenes = await open("scenes");
    scenes.data.scenes[0].label = "Study";
    const rename = change("scenes", scenes.revision, scenes.data.scenes);
    assert.ok((await rename.preview()).Scenes[0].length);
    await rename.accept();
    assert.equal((await open("scenes")).data.scenes[0].label, "Study");
    const settings = await open("room");
    const roomDraft = settings.data.room;
    roomDraft.scene_worker.max_attempts = roomDraft.scene_worker.max_attempts === 2 ? 3 : 2;
    const limits = change("room", settings.revision, { ...roomDraft, volume_ceiling_db: -15 });
    await limits.review(400);
    const attempts = change("room", settings.revision, roomDraft);
    assert.equal((await attempts.preview()).changes, "room");
    await attempts.accept();
    assert.deepEqual((await open("room")).data.room, roomDraft);

    const saved = room.flash;
    await room.stop();
    await boot(saved);
    await unlock();
    const { revision: key, data: backup } = await open("backup");
    assert.equal(backup.wheel.display.dark_after_seconds, 120);
    assert.equal(backup.wheel.scenes[0].label, "Study");
    assert.equal(backup.wheel.scene_worker.max_attempts, roomDraft.scene_worker.max_attempts);
    const restore = (value) => change("restore", key, value);
    const forged = structuredClone(original);
    forged.wheel.volume_ceiling_db = -20;
    for (const bad of [
        forged,
        { ...original, format: "future" },
        { ...original, token: "private" },
        "{",
        "x".repeat(16641),
        JSON.stringify(original).replace("{", '{"format":"other",'),
    ]) {
        await restore(bad).preview(400);
    }
    assert.equal((await restore(backup).preview()).changes, "");
    await restore(backup).review(400);
    const rollback = restore(original);
    const sections = (await rollback.preview()).changes;
    for (const label of ["display", "scenes", "room"]) assert.ok(sections.includes(label), sections);
    await rollback.accept();
    assert.deepEqual((await open("backup")).data, original);
    assert.match(drive.get("display.jsonc").toString(), /"dark_after_seconds": 60\b/);
    const pending = change("display", (await open("display")).revision, { ...data, dark_after_seconds: 180 });
    await pending.review();
    await room.api("logout", {});
    await room.advance(1100);
    await room.api("login", { password });
    await unlock();
    await pending.status(409);
    await pending.review(409);
    assert.deepEqual((await open("backup")).data, original);
    console.log("Passed live settings, local approval, isolation, USB, reboot and public restore.");
    await restoreWithReceiver(backup);
} finally {
    await room?.stop();
    denon.close();
}
process.exit(0);

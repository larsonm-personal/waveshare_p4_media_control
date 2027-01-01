import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { password, openRoom } from "./board.mjs";
import { television } from "./tv.mjs";
import { begin } from "../migration/device.mjs";
import { ownerWindow } from "../migration/probe.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const denon = await receiver();
const drive = new Map();
const endpoints = { "192.0.2.20:3001": tv.target, "192.0.2.10:8080": denon.target };
endpoints["192.0.2.11:8080"] = denon.target;
const route = (host, port) => endpoints[host + ":" + port];
let s;
async function boot(saved) {
    s = await openRoom(folder, image, {
        drive,
        saved,
        route,
    });
    await s.until(() => s.board.serial.includes("Webmin ready") && s.board.ready, "firmware startup");
    console.log("Live firmware booted", s.chip.emulated_us(), drive.size, "files");
    await s.api("state", undefined, 401);
    await s.api("login", { password });
    const view = await s.api("state");
    assert.ok(view.dial.commands.length);
    assert.ok(drive.has("pages/home.jsonc") && drive.has("pages/home.template.jsonc"));
    assert.ok(!JSON.stringify(view).includes("fixture-key"));
    return view;
}
async function ready() {
    for (let i = 0; i < 20; ++i) {
        const view = await s.api("state");
        if (view.readings.tv?.model === "Test TV" && view.readings.denon?.signal?.codec === "PCM")
            return view;
        await s.advance(200);
    }
    throw new Error("Missing equipment monitoring");
}
async function checkPicture() {
    const requests = tv.log.requests.length;
    const read = (status) => s.operation("picture", { group: "motion" }, status);
    let mode = "cinema";
    let changed = false;
    tv.log.setting = (key, send) => {
        if (key === "truMotionJudder") return send("error", {});
        if (key === "truMotionBlur") {
            if (changed) mode = "sports";
            return send("response", { settings: { [key]: 3 } });
        }
        return send("response", { settings: { [key]: key === "pictureMode" ? mode : "smooth" } });
    };
    const first = await read();
    assert.equal(first.tv.input, "HDMI_1");
    assert.deepEqual(first.receiver, { input: "BD", hdmi_in: "2160p", hdr_in: "HDR10", hdmi_out: "1080p" });
    assert.equal(first.settings.pictureMode.value, "cinema");
    assert.equal(first.settings.truMotionBlur.value, 3);
    assert.equal(first.settings.truMotionJudder.issue, "Not reported");
    changed = true;
    const mixed = await read(400);
    assert.match(mixed.error, /preset|picture/i);
    const second = await read();
    assert.equal(second.settings.pictureMode.value, "sports");
    assert.equal(second.receiver.input, first.receiver.input);

    const normal = tv.log.setting;
    let release;
    tv.log.setting = (key, send) => {
        if (key === "truMotionBlur") release = () => normal(key, send);
        else normal(key, send);
    };
    const pending = read(400);
    await s.until(() => release, "held LG setting");
    async function receiverInput(input) {
        denon.state.input = input;
        await s.api("refresh", {});
        for (let i = 0; i < 15; ++i) {
            await s.advance(100);
            const d = (await s.api("state")).readings.denon;
            if (d?.input === input && d.signal?.hdmi_in === "2160p") return;
        }
        throw new Error("No Denon video diagnostics for " + input);
    }
    await receiverInput("BT");
    release();
    tv.log.setting = normal;
    const interrupted = await pending;
    assert.match(interrupted.error, /input|picture|source/i);
    const phone = await read();
    assert.deepEqual(phone.receiver, { input: "BT" });
    await receiverInput("BD");
    const restored = await read();
    assert.deepEqual(restored.receiver, first.receiver);
    assert.notEqual(restored.session, first.session, "Old comparison survived an input change and return");
    assert.equal(tv.log.keys.length, 0);
    for (const uri of tv.log.requests.slice(requests)) assert.match(uri, /getSystemSettings$/);
    delete tv.log.setting;
    console.log(
        "LG picture report rejected a mixed preset, preserved partial results and accepted a fresh read.",
    );
}
function tvPress(view, key) {
    return {
        version: view.dial.version,
        handset: "tv",
        revision: view.dial.handsets.revision,
        x: key === "UP" ? 240 : 372,
        y: key === "UP" ? 518 : 876,
    };
}
async function fragmentedReport() {
    const before = tv.log.keys.length;
    const finish = tv.splitSource("com.webos.app.hdmi2");
    await s.advance(220);
    await s.api("input", tvPress(await ready(), "UP"));
    await s.advance(650);
    assert.equal(tv.log.keys.length, before, "Sent Up during a fragmented source change");
    finish();
    await s.advance(650);
    const view = await ready();
    assert.equal(view.readings.tv.app_id, "com.webos.app.hdmi2");
    assert.equal(tv.log.keys.length, before, "A rejected Up was replayed on the new input");
    await tvKey(view);
    assert.equal(tv.log.keys.length, before + 1);
    console.log("A partial LG source report blocked the old Up. A fresh press worked.");
}
async function tvKey(view, key = "UP", prefix = "lg-") {
    const trial = await begin(s, prefix + (key === "UP" ? "up" : "settings"), 3001);
    tv.log.trace = trial?.seen;
    const input = tvPress(view, key);
    const count = tv.log.keys.length;
    const start = performance.now();
    const request = s.api("input", input);
    await s.until(() => tv.log.keys.length > count, "TV button", 2500);
    console.log("LG", key, "received", Math.round(performance.now() - start), "ms after Webmin submission");
    assert.equal(tv.log.keys.at(-1), "type:button\nname:" + key + "\n\n");
    await request;
    await s.api("input", input, 409);
    await s.advance(150);
    assert.equal(tv.log.keys.length, count + 1, "A duplicate handset submission sent two keys");
    tv.log.trace = null;
    await trial?.finish(1);
}
async function tap(x, y) {
    s.board.pointer({ x, y });
    s.board.pointer(null);
    await s.advance(500);
}
async function fromTouchscreen() {
    const count = tv.log.keys.length;
    await tap(307, 75);
    assert.equal((await s.api("state")).dial.page, "handsets");
    await tap(340, 133);
    const dial = (await s.api("state")).dial;
    assert.equal(dial.panel_role, "tv");
    // Sync the artwork to the LG Up button, then operate it with GT911 touch.
    const height = (await s.api("remote-view", {})).profiles.tv.image.height;
    const position = await ownerWindow(s, "lg-position");
    await s.api("remote-position", {
        role: "tv",
        revision: dial.handsets.revision,
        view: { x: 0.5, y: 518 / height, scale: 1 },
    });
    await position?.("positionSave");
    const trial = await begin(s, "lg-panel", 3001);
    tv.log.trace = trial?.seen;
    await tap(233, 233);
    await s.until(() => tv.log.keys.length > count, "Touchscreen Up", 3000);
    assert.equal(tv.log.keys[count], "type:button\nname:UP\n\n");
    tv.log.trace = null;
    await trial?.finish(tv.log.keys.length - count);
    await tap(137, 77);
    assert.equal((await s.api("state")).dial.page, "home");
    assert.equal(tv.log.keys.length, count + 1);
    console.log("Touchscreen remote sent Up once on the same LG connection as Webmin.");
}
async function reconnect() {
    const count = tv.log.keys.length;
    const inputs = tv.log.inputs;
    tv.dropInput();
    await s.until(() => tv.log.inputs > inputs, "Input socket reconnect", 8000);
    await s.advance(400);
    assert.equal(tv.log.keys.length, count);
    await tvKey(await ready());
    assert.equal(tv.log.keys.length, count + 1);
    console.log("Lost LG input socket recovered without resending an old key.");
}
async function cancelPairing(action) {
    const prompt = tv.log.approvals;
    tv.holdApproval(true);
    const attempt = "lg-" + action;
    const pending = await s.api("tv", { host: "192.0.2.20", attempt });
    await s.until(() => tv.log.approvals > prompt, "TV approval prompt");
    if (action === "cancel") {
        // A delayed cancellation from the same browser must not dismiss this prompt.
        for (const stale of ["earlier", undefined]) {
            await s.api("cancel-pairing", { device: "tv", attempt: stale });
            const status = await s.api("operation", { ticket: pending.operation });
            assert.equal(status.operation, pending.operation);
        }
        console.log("A stale or missing cancellation ID left the new TV prompt open.");
    }
    if (action === "takeover") {
        const other = s.browser();
        await s.advance(1100);
        await other("login", { password });
        assert.equal((await other("state")).pairing, false);
        await other("operation", { ticket: pending.operation }, 409);
        await other("tv", { host: "192.0.2.20" }, 403);
        await s.advance(1100);
        await other("allow-pairing", { allow: true, password });
        assert.equal((await other("state")).pairing, true);
        assert.equal((await s.api("state")).pairing, false);
        await other("operation", { ticket: pending.operation }, 409);
        await s.api("tv", { host: "192.0.2.20" }, 403);
        await other("logout", {});
    } else if (action === "logout") await s.api("logout", {});
    else if (action === "disable") await s.api("allow-pairing", { allow: false });
    else await s.api("cancel-pairing", { device: "tv", attempt });
    tv.holdApproval(false);
    await s.advance(1100);
    if (action === "logout") {
        await s.api("state", undefined, 401);
        await s.api("login", { password });
    }
    await s.api("operation", { ticket: pending.operation }, 409);
    const view = await s.api("state");
    assert.equal(view.connected.tv, false);
    if (action !== "cancel") {
        assert.equal(view.pairing, false);
        await s.advance(1100);
        await s.api("allow-pairing", { allow: true, password });
    }
}
async function pendingEdit() {
    const { revision, pages } = await s.api("buttons");
    [pages.home.left, pages.home.right] = [pages.home.right, pages.home.left];
    return () => s.api("buttons", { action: "apply", revision, draft: JSON.stringify(pages) }, 409);
}
async function editDuringApproval() {
    const { revision, pages } = await s.api("buttons");
    const original = JSON.stringify(pages);
    const prompt = tv.log.approvals;
    tv.holdApproval(true);
    const { operation } = await s.api("tv", { host: "192.0.2.20", attempt: "edit" });
    await s.until(() => tv.log.approvals > prompt, "TV approval while editing");
    [pages.home.left, pages.home.right] = [pages.home.right, pages.home.left];
    await s.api("buttons", { action: "apply", revision, draft: JSON.stringify(pages) });
    tv.holdApproval(false);
    let result;
    for (let i = 0; i < 30; ++i) {
        await s.advance(120);
        result = await s.http("/api/operation", { ticket: operation });
        if (!result.content.operation) break;
    }
    assert.equal(result.status, 400);
    assert.match(result.content.error, /Approval expired/);
    assert.equal((await s.api("state")).connected.tv, false);
    const current = await s.api("buttons");
    await s.api("buttons", { action: "apply", revision: current.revision, draft: original });
    console.log("An edit during a TV prompt invalidated the late approval.");
}
try {
    const initial = await boot();
    assert.equal(initial.connected.tv, false);
    assert.equal((await s.http("/api/state", null, { Host: "localhost:18443" })).status, 403);
    await s.api("tv", { host: "192.0.2.20" }, 403);
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    console.log("Authenticated. Setup unlocked.");
    await s.api("tv", { host: "192.0.2.20" }, 400);
    await s.api("tv", { host: "192.0.2.20", attempt: "x".repeat(65) }, 400);
    await s.api("tv", { host: "198.51.100.3", attempt: "outside" }, 400);
    await s.api("tv", { host: "192.0.2.20\u0000extra", attempt: "invalid" }, 400);
    for (const action of ["cancel", "disable", "logout", "takeover"]) await cancelPairing(action);
    console.log("Cancel, closing setup, sign-out and a second browser rejected late TV approvals.");
    await editDuringApproval();
    const approvals = tv.log.approvals;
    await s.operation("tv", { host: "192.0.2.20", attempt: "approved" });
    console.log("Paired TV.");
    await s.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const state = await ready();
    assert.deepEqual(denon.state.writes, []);
    assert.equal(tv.log.approvals, approvals + 1);
    console.log("Receiver and TV readings live.");
    if (!process.argv.includes("--timing")) await checkPicture();
    await tvKey(await ready());
    await tvKey(await ready(), "QMENU");
    const view = await s.api("state");
    assert.match(view.dial.output.at(-1), /API sent/);
    const panel = Buffer.from(s.board.pixels);
    const settings = await s.api("input", { page: "settings", version: view.dial.version });
    await s.advance(220);
    assert.equal(settings.dial.page, "settings");
    assert.ok(!panel.equals(s.board.pixels));
    await s.api("input", { page: "home", version: view.dial.version }, 409);
    await s.api("input", { page: "home", version: settings.dial.version });
    await fromTouchscreen();
    if (process.argv.includes("--timing")) {
        const connections = tv.log.inputs;
        for (let i = 0; i < 8; ++i) {
            await tvKey(await ready(), "UP", "lg-warm-");
            await tvKey(await ready(), "QMENU", "lg-warm-");
        }
        assert.equal(tv.log.inputs, connections, "Warm keys reopened the LG input socket");
    }
    if (!process.argv.includes("--timing")) await fragmentedReport();
    await reconnect();
    console.log("Webmin input moved the DSI panel. A stale input was refused.");
    s.board.turn(-1);
    await s.advance(400);
    assert.deepEqual(denon.state.writes, []);
    const afterLimit = await s.api("volume-limit", { previous: state.volumeLimit, db: -40 });
    assert.equal(afterLimit.readings.denon.db, -45);
    assert.match(drive.get("room.jsonc").toString(), /"volume_ceiling_db": -40/);
    s.board.turn(-1);
    await s.until(() => s.board.serial.includes("Denon confirmed -45.5"), "Denon readback", 4500);
    assert.deepEqual(denon.state.writes, ["/goform/formiPhoneAppVolume.xml?1+-45.5"]);
    console.log("Physical knob -> guarded Denon volume request -> readback.");
    const saved = s.flash;
    await s.stop();
    await boot(saved);
    await tvKey(await ready());
    assert.equal(tv.log.approvals, approvals + 1);
    assert.ok(tv.log.resumptions >= 2);
    assert.equal(denon.state.writes.length, 1);
    console.log("Cold boot preserved pairings, settings and credentials. No repeated write.");
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    const original = { host: "192.0.2.10", model: "AVR-X3900H" };
    const replacement = { ...original, host: "192.0.2.11" };
    await s.api("denon", replacement, 409);
    await s.api("denon", { ...replacement, replace: "192.0.2.12" }, 409);
    assert.equal((await s.api("state")).volumeLimit.db, -40);
    const rejectOldReceiver = await pendingEdit();
    const beforeReplacement = await s.api("state");
    const oldLimit = beforeReplacement.volumeLimit;
    const oldForget = { device: "denon", revision: beforeReplacement.guide.revision };
    const changed = await s.operation("denon", { ...replacement, replace: original.host });
    await rejectOldReceiver();
    await s.api("forget", oldForget, 409);
    await s.api("forget", { device: "denon" }, 409);
    await s.api("volume-limit", { previous: oldLimit, db: -36 }, 409);
    assert.deepEqual((await s.api("state")).volumeLimit, changed.volumeLimit);
    assert.equal(changed.volumeLimit.host, replacement.host);
    assert.equal(changed.volumeLimit.db, null);
    const restored = await s.operation("denon", { ...original, replace: replacement.host });
    assert.equal(restored.volumeLimit.db, null);
    await s.api("volume-limit", { previous: state.volumeLimit, db: -40 }, 409);
    await s.api("volume-limit", { previous: restored.volumeLimit, db: -40 });
    await ready();
    console.log("Replacing a saved receiver required its current address and cleared its old limit.");
    // The original host is back. An old request for that same host
    // must not clear the replacement pairing or its new limit.
    await s.api("forget", oldForget, 409);
    const rejectPreReset = await pendingEdit();
    const beforeReset = await s.api("state");
    assert.equal(beforeReset.volumeLimit.db, -40);
    await s.api("input", { page: "settings", version: beforeReset.dial.version });
    s.board.turn(-24);
    await s.advance(850);
    await tap(233, 323);
    assert.equal((await s.api("state")).volumeLimit.db, -40);
    await tap(233, 263);
    const reset = await ready();
    await rejectPreReset();
    assert.deepEqual(reset.volumeLimit, { ...state.volumeLimit, revision: reset.volumeLimit.revision });
    assert.notEqual(reset.volumeLimit.revision, state.volumeLimit.revision);
    await s.api("volume-limit", { previous: state.volumeLimit, db: -40 }, 409);
    assert.equal(tv.log.approvals, approvals + 1);
    assert.equal(denon.state.writes.length, 1);
    assert.ok(!drive.get("room.jsonc").toString().includes('"volume_ceiling_db": -40'));
    console.log("Restore defaults required confirmation and preserved login and equipment.");
    const cleared = await s.api("forget", { device: "denon", revision: reset.guide.revision });
    assert.equal(cleared.connected.denon, false);
    assert.ok(cleared.connected.tv);
    await s.api("forget", { device: "tv", revision: reset.guide.revision }, 409);
    console.log(
        "Stale Forget kept both replacement receivers and the TV. A fresh request cleared only the receiver.",
    );
    process.exit(0);
} catch (error) {
    console.error(error, s?.board.serial.slice(-1900), tv.log.controls, tv.log.inputs, denon.state.reads);
    process.exit(1);
}

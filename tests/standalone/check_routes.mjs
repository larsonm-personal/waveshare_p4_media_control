// The Webmin page can miss brief transitions. The guest observes the
// actual SSAP and Denon sessions between requests without sending commands.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key] = process.argv.slice(2);
const tv = await television({ cert: readFileSync(cert), key: readFileSync(key) });
const receiverPeer = await receiver();
receiverPeer.state.db = -42.5;
receiverPeer.state.mute = true;
const endpoints = { "192.0.2.20:3001": tv.target, "192.0.2.10:8080": receiverPeer.target };
const room = await openRoom(folder, image, { route: (host, port) => endpoints[host + ":" + port] });
const { board, api, advance, until } = room;
const post = (action, id, status = 200) => api("route-recording", { action, id }, status);
try {
    await until(() => board.serial.includes("Webmin ready"), "startup");
    await post("start", undefined, 401);
    await api("login", { password });
    await post("start", undefined, 409);
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    await room.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await room.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const other = room.browser();
    await advance(1100);
    await other("login", { password });
    for (let i = 0; i < 18; ++i) {
        const view = await api("state");
        if (view.readings.tv?.on && view.readings.denon?.input === "BD") break;
        await advance(180);
    }
    const { id } = await post("start");
    assert.ok(id > 0);
    for (const action of [
        "start",
        "dark",
        "stable",
        "captions_visible",
        "no_captions_visible",
        "discard",
        "download",
    ]) {
        await other("route-recording", { action, id }, 409);
    }
    assert.equal((await other("state")).routeRecording, undefined);
    assert.equal((await api("state")).routeRecording.id, id);

    // No dashboard read between these two reports.
    tv.reportPower(false);
    await advance(700);
    tv.reportPower(true);
    await advance(700);
    await post("stable", id);
    await post("captions_visible", id);
    await post("no_captions_visible", id);
    receiverPeer.state.input = "MPLAY";
    await api("refresh", {});
    await advance(950);
    const log = await post("download", id);
    assert.deepEqual(
        log.events.filter((r) => r.device === "tv").map((r) => r.on),
        [true, false, true],
    );
    const changes = log.events.slice(4);
    assert.deepEqual(
        changes.filter((r) => r.device === "screen").map((r) => r.observed),
        ["stable", "captions_visible", "no_captions_visible"],
    );
    assert.ok(changes.some((r) => r.device === "denon" && r.input === "MPLAY"));
    assert.ok(log.events.every((row, i) => !i || log.events[i - 1].at_ms <= row.at_ms));
    assert.ok(log.elapsed_ms >= changes.at(-1).at_ms && changes[0].at_ms > 0);
    assert.doesNotMatch(JSON.stringify(log), /fixture-key|192\.0\.2|Test TV|HDMI 1|volume|mute/);
    assert.equal(log.tv_gap, undefined);
    assert.equal(log.events.find((row) => row.device === "denon").input, "BD");
    assert.equal(log.events.find((row) => row.device === "tv").input_id, "HDMI_1");
    const replacement = await post("start");
    await post("discard", id, 409);
    await post("download", id, 409);
    await post("dark", replacement.id);

    // Two ports claim the same foreground app. The device must keep the
    // app visible without choosing the last entry or retaining HDMI 1.
    const ports = [1, 2].map((n) => ({
        id: "HDMI_" + n,
        label: "Private " + n,
        appId: "com.webos.app.hdmi" + n,
    }));
    tv.reportInputs([ports[0], { ...ports[1], appId: ports[0].appId }]);
    await advance(700);
    // The phone can still compare sound output, level and mute with the
    // front panels even when the TV cannot identify its input.
    const { tv: conflict, denon } = (await api("state")).readings;
    assert.equal(denon.db, -42.5);
    assert.equal(denon.muted, true);
    assert.equal(conflict.model, "Test TV");
    assert.equal(conflict.sound_output, "external_arc");
    assert.equal(conflict.app_id, ports[0].appId);
    assert.equal(conflict.input_unresolved, true);
    assert.equal(conflict.input_id, undefined);
    assert.equal(conflict.input_label, undefined);
    tv.reportInputs(ports);
    await advance(700);
    const restored = (await api("state")).readings.tv;
    assert.equal(restored.input_id, "HDMI_1");
    assert.equal(restored.input_unresolved, undefined);

    // One TV can stay on HDMI 1 while the receiver changes its own source.
    // A built-in app must not inherit that HDMI ID.
    const approvals = tv.log.approvals;
    const resumed = tv.log.resumptions;
    tv.splitSource("org.example.player")();
    await advance(500);
    tv.splitSource("com.webos.app.hdmi1")();
    await advance(500);
    tv.reportPower(false);
    await advance(500);
    tv.dropControl();
    await advance(600);
    tv.reportPower(true);
    await until(() => tv.log.resumptions > resumed, "reuse the saved TV key", 12000);
    await advance(900);
    const recovered = await api("state");
    assert.equal(recovered.readings.tv.on, true);
    assert.equal(recovered.readings.tv.input_id, "HDMI_1");
    assert.equal(recovered.readings.denon.input, "MPLAY");
    assert.equal(tv.log.approvals, approvals);
    const trace = await post("download", replacement.id);
    const rows = trace.events.filter((row) => row.device === "tv");
    const unconfirmed = rows.findIndex((row) => row.input_unresolved);
    assert.ok(unconfirmed > 0);
    assert.equal(rows[unconfirmed].app_id, ports[0].appId);
    assert.equal(rows[unconfirmed].input_id, undefined);
    assert.equal(rows[unconfirmed + 1].input_id, "HDMI_1");
    assert.doesNotMatch(JSON.stringify(trace), /Private/);
    console.log("Conflicting LG ports stayed unconfirmed until a unique mapping returned.");
    const app = rows.find((row) => row.app_id === "org.example.player");
    assert.ok(app);
    assert.equal(app.input_id, undefined);
    assert.equal(app.input_unresolved, undefined);
    const gap = rows.findIndex((row) => row.issue === "Unavailable");
    assert.ok(gap > 0, JSON.stringify(rows));
    assert.equal(rows[0].input_id, "HDMI_1");
    assert.equal(rows[gap - 2].input_id, "HDMI_1");
    assert.equal(rows[gap - 1].on, false);
    assert.deepEqual(trace.tv_gap, {
        at_ms: rows[gap].at_ms,
        issue: "Unavailable",
        previous_on: false,
    });
    assert.deepEqual(recovered.routeRecording.tv_gap, trace.tv_gap);
    assert.equal(rows.at(-1).on, true);
    console.log("The puck recorded standby and disconnect between reads and reused the LG key.");
    await post("discard", replacement.id);
    assert.equal((await api("state")).routeRecording, undefined);
    const last = await post("start");
    await api("logout", {});
    await advance(1100);
    await api("login", { password });
    await post("download", last.id, 409);
    assert.equal((await api("state")).routeRecording, undefined);
    assert.deepEqual(receiverPeer.state.writes, []);
    assert.deepEqual(tv.log.keys, []);
    assert.ok(!tv.log.requests.some((path) => /turnOff|switchInput/.test(path)));
    console.log("A brief standby survived between Webmin reads. Screen and receiver changes were separate.");
    console.log(
        "Other sessions and stale requests were refused. Logout cleared the trace. No commands sent.",
    );
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-550));
    process.exit(1);
}

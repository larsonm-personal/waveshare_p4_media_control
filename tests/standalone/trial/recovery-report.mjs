import assert from "node:assert/strict";
import { openRoom, password } from "../board.mjs";
import { inspect } from "../outage.mjs";
import { receiver } from "../receiver.mjs";

const [folder, image] = process.argv.slice(2);
const denon = await receiver();
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? denon.target : undefined),
});
const { board, api, until, advance } = room;
const ready = () => inspect(room, "receiver ready", (v) => v.readings.denon?.db === -45, 24000);

try {
    await until(() => board.serial.includes("Webmin ready"), "first listener", 24000);
    await api("recovery", undefined, 401);
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host, model: denon.state.model });
    await api("volume-limit", { previous: info.volumeLimit, db: -40 });
    await ready();
    denon.state.offline = true;
    await inspect(
        room,
        "service interrupted",
        (v) => ["stale", "unavailable"].includes(v.health.devices.denon),
        30000,
    );
    const offset = board.serial.length;
    room.trial([0, 0, 0, 0, 0, 0]);
    await until(() => board.serial.slice(offset).includes("Trial lease 0 "), "station down", 18000);
    await advance(1600);
    denon.state.offline = false;
    room.trial([0, 3, 0, 3, 1, 0]);
    await until(() => board.serial.slice(offset).includes("Webmin ready"), "listener retry", 24000);
    room.address("192.0.2.3");
    await api("recovery", undefined, 401);
    const reader = room.browser();
    await reader("login", { password });
    await inspect({ ...room, api: reader }, "fresh readings", (v) => v.readings.denon?.db === -45, 24000);
    board.turn(-1);
    await until(() => board.serial.slice(offset).includes("Denon confirmed -45.5"), "fresh control");
    await reader("watch", { active: false });
    await advance(1200);
    let probes = 0;
    denon.state.trace = () => ++probes;
    const report = await reader("recovery");
    await advance(1000);
    assert.equal(probes, 0);
    assert.equal(denon.state.writes.length, 1);
    assert.ok(!JSON.stringify(report).includes(host));
    const rows = report.events.map((e) => e.source + " " + e.state).join(",");
    console.log(rows, report.workers);
    assert.match(rows, /denon (failed|stale).*Wi-Fi offline.*Wi-Fi online.*Webmin retry HTTPS.*Webmin ready/);
    assert.match(rows, /Wi-Fi online.*denon reporting.*Updates paused/);
    assert.ok(report.listenerRetries >= 2);
    const worker = report.workers.find((w) => w.worker === "denon");
    assert.equal(worker.queued, 1);
    assert.equal(worker.reports, 1);
    assert.ok(worker.changes >= 1);
} finally {
    await room.stop();
    denon.close();
}
process.exit(0);

import assert from "node:assert/strict";
import { Agent } from "node:https";
import { openRoom, password } from "../board.mjs";
import { receiver } from "../receiver.mjs";
import { sampleHeap } from "./capacity.mjs";
import { checkRetention } from "./retention.mjs";

const start = performance.now();
const [folder, image] = process.argv.slice(2);
const denon = await receiver();
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? denon.target : undefined),
});
const { board, api, until, advance } = room;

async function renew(index) {
    const offset = board.serial.length;
    room.trial([0, 0, 0, 0, 0, 0]);
    await until(() => board.serial.slice(offset).includes("Trial lease 0 "), "station down", 18000);
    const before = board.serial.length;
    const next = index % 2 ? 2 : 3;
    room.trial([0, next, 0, 3, 0, 0]);
    await until(() => board.serial.slice(before).includes("Webmin ready"), "listener restart", 24000);
    room.address("192.0.2." + next);
}

async function measure(index, phase) {
    const visitor = { cookie: "", agent: new Agent({ keepAlive: true }) };
    try {
        if (phase !== "idle") await api("login", { password }, 200, visitor);
        if (phase === "reads") {
            await api("state", undefined, 200, visitor);
            await api("dial", undefined, 200, visitor);
        }
    } finally {
        visitor.agent.destroy();
    }
    // Each response has drained. Allow the guest to process TLS shutdown.
    await advance(1300);
    const sample = await sampleHeap(room, index);
    console.log("Lease", index + 1, phase, JSON.stringify(sample));
    return sample;
}

async function confirmInput() {
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host, model: "AVR-X3900H" });
    await api("volume-limit", { previous: info.volumeLimit, db: -40 });
    await advance(700);
    assert.equal((await api("state")).readings.denon.db, -45);
    const offset = board.serial.length;
    board.turn(-1);
    await until(() => board.serial.slice(offset).includes("Denon confirmed -45.5"), "confirmed turn");
    assert.equal(denon.state.db, -45.5);
    assert.equal(denon.state.writes.length, 1);
    await advance(300);
    const middle = () => board.pixels.subarray(233 * 932, 234 * 932);
    const home = Buffer.from(middle());
    board.pointer({ x: 233, y: 411 });
    board.pointer(null);
    await until(() => !board.queue.length && !board.touch.unread && !home.equals(middle()), "touch repaint");
}

try {
    await until(() => board.ready && board.serial.includes("Webmin ready"), "Webmin", 24000);
    const visits = [];
    for (const [index, phase] of ["idle", "login", "reads", "reads", "reads", "reads"].entries()) {
        const sample = await measure(index, phase);
        if (phase === "reads") visits.push(sample);
        if (visits.length === 4) checkRetention(visits);
        await renew(index);
    }
    await confirmInput();
    console.log("Passed: fresh login, confirmed turn and touch repaint");
} finally {
    console.log(
        "Seconds",
        (performance.now() - start) / 1000,
        "host",
        room.chip.emulated_us() / 1e6,
        "guest",
    );
    await room.stop();
    denon.close();
}
process.exit(0);

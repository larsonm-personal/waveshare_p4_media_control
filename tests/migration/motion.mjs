// Optional continuous motion check on a normal image with no timing patch.
// node tests/migration/motion.mjs EMULATOR MERGED_BIN [--state] [--separate] [--taps | --require-taps]
import assert from "node:assert/strict";
import { Agent } from "node:https";
import { openRoom, password } from "../standalone/board.mjs";
import { trackContact } from "./contact.mjs";
import { taps } from "./taps.mjs";

const [folder, image, ...options] = process.argv.slice(2);
for (const flag of options) {
    assert.ok(["--state", "--separate", "--taps", "--require-taps"].includes(flag), flag);
}
const requireTaps = options.includes("--require-taps");
const endpoint = options.includes("--state") ? "state" : "dial";
const separate = options.includes("--separate");
const room = await openRoom(folder, image);
const now = () => room.chip.emulated_us();
// Eight 120 px out-and-back strokes. The original short swipe offers
// motion only every 40 ms, so it cannot exercise the display at 60 Hz.
const motion = Array.from({ length: 240 }, (_, i) => [
    (i * 1000) / 60,
    { x: 232, y: 300 - (15 - Math.abs((i % 30) - 15)) * 8 },
]);
motion.push([4000, null]);

function pace(times) {
    // Use the middle three seconds for all readers. Exclude setup and
    // time spent draining the final update after the finger lifts.
    const active = times.filter((t) => t >= 500000 && t < 3500000);
    const gaps = active
        .slice(1)
        .map((t, i) => t - active[i])
        .sort((a, b) => a - b);
    assert.ok(gaps.length, "no continuing motion");
    return { changed: active.length, p95: gaps[Math.ceil(gaps.length * 0.95) - 1], worst: gaps.at(-1) };
}

async function watch(client, period, start) {
    const times = [],
        elapsed = [];
    let previous,
        tag,
        responses = 0,
        newConnections = 0,
        hits = 0,
        bytes = 0;
    while (now() - start < 4000000) {
        const sent = now();
        const result = await room.http("/api/" + endpoint, null, tag ? { "If-None-Match": tag } : {}, client);
        const received = now();
        ++responses;
        if (!result.reused) ++newConnections;
        elapsed.push(received - sent);
        if (result.status === 304) {
            assert.ok(tag);
            assert.equal(result.headers.etag, tag);
            ++hits;
        } else {
            assert.equal(result.status, 200);
            const dial = result.content.dial;
            assert.equal(dial.page, "settings");
            assert.ok(dial.commands.length);
            const visible = JSON.stringify([dial.commands, dial.row]);
            if (previous !== visible) times.push(received - start);
            previous = visible;
            bytes += Buffer.byteLength(JSON.stringify(result.content));
            tag = result.headers.etag;
            if (endpoint === "dial") assert.ok(tag);
        }
        const wait = period - (received - sent) / 1000;
        if (wait > 0) await room.advance(wait);
    }
    elapsed.sort((a, b) => a - b);
    const requestP95 = elapsed[Math.ceil(elapsed.length * 0.95) - 1];
    return { period, responses, newConnections, hits, bytes, requestP95, ...pace(times) };
}

async function run(clients) {
    const { api, board } = room;
    const { dial } = await api(endpoint);
    await api("input", { version: dial.version, page: "settings" });
    await room.advance(300);
    const pixels = [];
    let readers;
    const during = async () => {
        const start = now();
        readers = await Promise.all(clients.map((c, i) => watch(c, i ? 240 : 80, start)));
    };
    const result = await trackContact(room, motion, during, 460, (t) => pixels.push(t));
    assert.equal(board.touch.unread, false, "unread final release");
    assert.equal((await api(endpoint)).dial.page, "settings");
    const { missed, reads, first, observations } = result;
    // Each unconsumed report is counted once when overwritten. The driver
    // can sample the same register again before another report arrives.
    assert.ok(reads >= motion.length - missed);
    const late = Math.max(...observations.map((us, i) => Math.round(us - motion[i][0] * 1000)));
    const panel = pace(pixels);
    console.log("motion", JSON.stringify({ endpoint, separate, missed, reads, first, late, panel, readers }));
    // Timing varies across boots. Flag these cases for a repeat, independently
    // of the explicit assertions about delivery and correct page changes.
    if (separate && endpoint === "dial") {
        const warn = (reason) => console.warn("Check motion with", readers.length, "viewers,", reason);
        if (readers.some((r) => r.newConnections)) warn("a viewer reconnected");
        if (missed) warn(`${missed} touch reports overwritten`);
        if (panel.changed < 3 * 55) warn("fewer than 55 changed panel frames/s");
        if (readers.length && readers[0].changed < 3 * 10) warn("fewer than 10 active viewer updates/s");
    }
}

// In the original trial both authenticated sessions share Node's pool.
// Separate agents let the second login warm its own socket, like a second phone.
const agent = separate ? new Agent({ keepAlive: true, maxSockets: 1 }) : undefined;
try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    await run([]);
    await run([undefined]); // Main login is the first viewer.
    const second = { cookie: "", agent };
    await room.api("login", { password }, 200, second);
    await run([undefined, second]);
    if (requireTaps || options.includes("--taps")) {
        for (const clients of [[], [undefined], [undefined, second]]) {
            await taps(room, endpoint, clients, requireTaps);
        }
    }
} finally {
    agent?.destroy();
    await room.stop();
}

// The simulated network has process-lifetime timers.
process.exit(0);

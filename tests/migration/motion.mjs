// Optional continuous motion check on a normal image with no timing patch.
// node tests/migration/motion.mjs EMULATOR MERGED_BIN [--state] [--separate] [--stall] [--taps | --require-taps]
import assert from "node:assert/strict";
import { Agent } from "node:https";
import { openRoom, password } from "../standalone/board.mjs";
import { incomplete } from "../standalone/trial/leases.mjs";
import { trackContact } from "./contact.mjs";
import { taps } from "./taps.mjs";

const [folder, image, ...options] = process.argv.slice(2);
for (const flag of options) {
    assert.ok(["--state", "--separate", "--stall", "--taps", "--require-taps"].includes(flag), flag);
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

function pace(times, begin = 500000, end = 3500000) {
    // Use the middle three seconds for all readers. Exclude setup and
    // time spent draining the final update after the finger lifts.
    const active = times.filter((t) => t >= begin && t < end);
    const gaps = active
        .slice(1)
        .map((t, i) => t - active[i])
        .sort((a, b) => a - b);
    assert.ok(gaps.length, "no continuing motion");
    return { changed: active.length, p95: gaps[Math.ceil(gaps.length * 0.95) - 1], worst: gaps.at(-1) };
}

// The board counts only frames with reported bands. Use the DSI serial to
// find intervening scans with no changed pixels, including omitted bands.
function panelPace(pixels, begin = 500000, end = 3500000) {
    const active = pixels.filter(({ t }) => t >= begin && t < end);
    const times = active.map(({ t }) => t);
    const stats = pace(times, begin, end);
    let consecutive = 0;
    for (let i = 1; i < active.length; i++) {
        const skipped = active[i].id - active[i - 1].id - 1;
        assert.ok(Number.isSafeInteger(skipped) && skipped >= 0, "DSI frame serial reversed");
        consecutive = Math.max(consecutive, skipped);
    }
    // The first and last partial intervals are not part of the serial span.
    // Bound their silence separately so a late start or early stop is visible.
    const span = active.at(-1).id - active[0].id + 1;
    const silence = Math.max(times[0] - begin, stats.worst, end - times.at(-1));
    return { ...stats, span, consecutive, silence };
}

// Start a second TLS connection during steady motion and stop halfway
// through its request headers. Observe actual closure, not a fixed delay.
async function interrupt(start) {
    await room.advance(800);
    const pending = await incomplete(room, 2);
    try {
        assert.equal(pending.destroyed, false);
        const begin = now() - start;
        let end;
        pending.once("close", () => {
            end = now() - start;
        });
        pending.resume();
        await room.until(() => end !== undefined, "partial HTTPS request closed", 3000);
        assert.ok(begin < end && end < 4000000, "stall outside the moving gesture");
        return { begin, end };
    } finally {
        pending.destroy();
    }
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
    return {
        times,
        stats: {
            period,
            responses,
            newConnections,
            hits,
            bytes,
            requestP95,
            requestMax: elapsed.at(-1),
            ...pace(times),
        },
    };
}

async function run(clients, pause = false) {
    const { api, board } = room;
    const { dial } = await api(endpoint);
    await api("input", { version: dial.version, page: "settings" });
    await room.advance(300);
    const pixels = [];
    let readers, stall;
    const during = async () => {
        const start = now();
        const [samples, blocked] = await Promise.all([
            Promise.all(clients.map((c, i) => watch(c, i ? 240 : 80, start))),
            pause ? interrupt(start) : undefined,
        ]);
        readers = samples.map((sample) => sample.stats);
        if (blocked) {
            stall = blocked;
            for (const { times, stats } of samples) {
                assert.ok(
                    times.some((t) => t < blocked.begin),
                    "no viewer update before stall",
                );
                const resumed = times.find((t) => t >= blocked.end);
                assert.ok(resumed < 4000000, "viewer did not recover during motion");
                stats.resume = resumed - blocked.end;
            }
        }
    };
    const result = await trackContact(room, motion, during, 460, (t) =>
        pixels.push({ t, id: board.lastFrame }),
    );
    assert.equal(board.touch.unread, false, "unread final release");
    assert.equal((await api(endpoint)).dial.page, "settings");
    const { missed, reads, first, observations } = result;
    // Each unconsumed report is counted once when overwritten. The driver
    // can sample the same register again before another report arrives.
    assert.ok(reads >= motion.length - missed);
    const late = Math.max(...observations.map((us, i) => Math.round(us - motion[i][0] * 1000)));
    const panel = panelPace(pixels);
    if (stall) {
        stall.panel = panelPace(pixels, stall.begin, stall.end);
        assert.ok(stall.panel.silence < (stall.end - stall.begin) / 2, "scroll stopped during HTTPS stall");
        assert.equal(missed, 0, "lost local touch during stalled viewer trial");
    }
    console.log(
        "motion",
        JSON.stringify({ endpoint, separate, missed, reads, first, late, panel, readers, stall }),
    );
    // Timing varies across boots. Flag these cases for a repeat, independently
    // of the explicit assertions about delivery and correct page changes.
    if (separate && endpoint === "dial") {
        const warn = (reason) => console.warn("Check motion with", readers.length, "viewers,", reason);
        if (readers.some((r) => r.newConnections)) warn("a viewer reconnected");
        if (missed) warn(`${missed} touch reports overwritten`);
        if (panel.changed < 3 * 55) warn("fewer than 55 changed panel frames/s");
        if (!stall && readers.length && readers[0].changed < 3 * 10)
            warn("fewer than 10 active viewer updates/s");
    }
}

// In the original trial both authenticated sessions share Node's pool.
// Separate agents let the second login warm its own socket, like a second phone.
const agent = separate ? new Agent({ keepAlive: true, maxSockets: 1 }) : undefined;
try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    await run([]);
    if (options.includes("--stall")) {
        await run([], true);
        await run([undefined], true);
    }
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

// An optional ESP-EMU timing run. No physical port or live service.
// node tests/migration/timing.mjs EMULATOR MERGED_BIN [--plain] [--load] [--events]
import assert from "node:assert/strict";
import { trackContact } from "./contact.mjs";
import { sample, summarize } from "./probe.mjs";
import { openRoom, password } from "../standalone/board.mjs";

const [folder, image, ...options] = process.argv.slice(2);
const plain = options.includes("--plain");
const showEvents = options.includes("--events");
const requireTaps = options.includes("--require-taps");
const room = await openRoom(folder, image);
const { board, chip } = room;
const time = () => chip.emulated_us();
const samples = [];
function emit(row) {
    samples.push(row);
    console.log("sample", JSON.stringify(row));
}
function summary() {
    const dist = (values) => {
        const times = values.filter((x) => x !== undefined).sort((a, b) => a - b);
        if (!times.length) return "-";
        return [0.5, 0.95, 1].map((p) => times[Math.ceil(p * times.length) - 1]).join("/");
    };
    for (const label of ["tap20", "tap96", "preview20", "preview96"]) {
        const rows = samples.filter((r) => r.label === label);
        const hits = rows.filter((r) => r.page === "handsets" && r.first !== undefined);
        console.log(
            label,
            hits.length + "/" + rows.length,
            "guest us median/p95/max from injection to pixels",
            dist(hits.map((r) => r.first)),
            "release to changed center row",
            dist(hits.map((r) => (r.center === undefined ? undefined : r.center - r.observations.at(-1)))),
            "captured up to decision start",
            dist(hits.map((r) => r.timing.toDecision)),
            "up to decision end",
            dist(hits.map((r) => r.timing.decided)),
            "up to last flush",
            dist(hits.map((r) => r.timing.last)),
        );
        if (requireTaps) {
            assert.equal(hits.length, rows.length, label);
            for (const tap of hits)
                assert.ok(tap.center > tap.observations.at(-1), "missing page after release");
        }
    }
}
const idle = () => room.advance(240);

const collect = () => sample(room, plain);
function timings(events) {
    const at = (tag) => events.find((e) => e.tag === tag)?.at;
    const up = at("up");
    const offset = (value) => (value !== undefined && up !== undefined ? value - up : undefined);
    const choose = events.find((e) => e.tag === "decision" && e.at >= up);
    const frame = events.find((e) => e.tag === "band" && e.at >= up);
    const last = events.find((e) => e.tag === "last" && e.at >= frame?.at);
    const count = (tag) => events.filter((e) => e.tag === tag).length;
    return {
        down: count("down"),
        up: count("up"),
        lost: count("lost"),
        moves: count("move"),
        toDecision: offset(choose?.at),
        decided: choose ? offset(choose.at + choose.span) : undefined,
        effect: offset(at("dispatch")),
        first: offset(frame?.at),
        last: offset(last?.at),
        dirty: events.filter((e) => e.tag === "dirty").reduce((n, e) => n + e.value, 0),
        bands: count("band"),
        ...summarize(events),
    };
}

async function contact(label, actions, during, settle) {
    const observed = await trackContact(room, actions, during, settle);
    const { state, events, heap, stack } = await collect();
    if (showEvents) console.log("events", JSON.stringify({ label, events }));
    const row = {
        label,
        ...observed,
        page: state.dial.page,
        position: state.dial.row,
        timing: timings(events),
        heap,
        stack,
    };
    emit(row);
    return row;
}

async function page(page) {
    const state = await room.api("dial");
    if (state.dial.page !== page || page === "settings")
        await room.api("input", { page, version: state.dial.version });
    await idle();
    await collect();
}
async function press(duration, phase, during, label = "tap") {
    await page("home");
    await room.advance(phase);
    return contact(
        label + duration,
        [
            [0, { x: 307, y: 75 }],
            [duration, null],
        ],
        during,
    );
}
const slide = Array.from({ length: 16 }, (_, i) => [i * 40, { x: 232, y: 300 - (i < 9 ? i : 16 - i) * 17 }]);
slide.push([640, null]);

function checkSwipe(row) {
    assert.equal(row.page, "settings");
    if (!plain) {
        assert.equal(row.timing.down, 1);
        assert.equal(row.timing.up, 1);
    }
    if (requireTaps) {
        // The final displacement alone can look correct even if a cold
        // TLS connection stalled input in the middle of a swipe.
        assert.deepEqual(row.overwritten, [], row.label + " dropped touch reports (guest us)");
        assert.equal(board.touch.unread, false, "unread release");
        assert.equal(row.position, 17 / 60, "lost final swipe displacement");
    }
}

async function load() {
    const second = room.browser();
    await room.advance(1100); // Observe the firmware login interval.
    await second("login", { password });
    const { revision, pages } = await room.api("buttons");
    pages.home.by_scene = Object.fromEntries(
        ["disc", "shield", "roku", "phone"].map((key) => [key, { center: "pause" }]),
    );
    const text = JSON.stringify(pages);
    const draft = text + " ".repeat(16384 - Buffer.byteLength(text));
    const previewUs = [];
    const delivery = [];
    const preview = async () => {
        // Include upload and response delivery. The firmware's editor
        // span alone omits serialization and network work outside it.
        const start = time();
        const response = await room.http("/api/buttons", { revision, draft, action: "preview" });
        const end = time();
        previewUs.push(end - start);
        delivery.push({
            headers: response.headersAt - start,
            body: end - response.headersAt,
            reused: response.reused,
        });
        assert.equal(response.status, 200);
        const result = response.content;
        assert.ok(result.Settings.length > 1 && result["Home / phone"].length);
    };
    const observer = async () => {
        for (let i = 0; i < 4; ++i) {
            const view = await second("dial");
            assert.ok(view.dial.commands.length);
            await room.advance(145);
        }
    };
    const work = () => Promise.all([preview(), observer()]);
    for (let round = 0; round < 3; ++round) {
        await page("settings");
        const scroll = await contact("busyScroll", slide, work, 500);
        checkSwipe(scroll);
        for (const ms of [20, 96]) {
            const tap = await press(ms, 3 + round * 7, work, "busyTap");
            assert.equal(tap.page, "handsets");
            assert.ok(tap.first);
        }
    }
    // A tap starting with the upload can finish before the firmware has
    // received the draft. Sweep the validation and page preparation window.
    for (const offset of [103, 151, 199]) {
        await page("home");
        const request = work();
        await room.advance(offset);
        const tap = await contact(
            "during" + offset,
            [
                [0, { x: 307, y: 75 }],
                [20, null],
            ],
            () => request,
        );
        assert.equal(tap.page, "handsets");
        assert.ok(tap.first);
        if (!plain) {
            assert.equal(tap.timing.down, 1);
            assert.equal(tap.timing.up, 1);
        }
    }
    // Repeat the physical settings flow. Read the public mirror before
    // requesting a stale save from a second authenticated browser.
    await page("settings");
    const tap = async (x, y) => {
        board.pointer({ x, y });
        board.pointer(null);
        await room.advance(520);
    };
    await tap(233, 143);
    board.turn(-24);
    await room.advance(840);
    await tap(233, 263);
    await room.until(
        () => /"dark_after_seconds": 120\b/.test(room.drive.get("display.jsonc").toString()),
        "save timeout",
        6500,
    );
    const saved = await collect();
    emit({ label: "localSave", timing: summarize(saved.events), heap: saved.heap, stack: saved.stack });
    if (!plain) assert.ok(saved.events.some((e) => e.tag === "localSave"));
    const reject = () => second("buttons", { revision, draft, action: "apply" }, 409);
    const stale = await press(20, 5, reject, "stale");
    assert.equal(stale.page, "handsets");
    assert.equal(stale.timing.editCommit, undefined);
    assert.equal(stale.timing.commit, undefined);
    const active = await second("buttons");
    await second("logout", {});
    await second("buttons", { revision: active.revision, draft, action: "apply" }, 401);
    await second("buttons", { revision, draft, action: "preview" }, 401);
    await page("home");
    const after = await press(20, 4, undefined, "after");
    assert.equal(after.page, "handsets");
    if (!plain) assert.equal(after.timing.commands, undefined);
    assert.equal(previewUs.length, 12);
    console.log("preview delivery in guest us", JSON.stringify(delivery));
    console.log("preview requests in guest us", JSON.stringify(previewUs));
    console.log("Repeated full preview, second observer, local save, stale apply and logout passed.");
}

async function run() {
    await room.until(() => board.ready && board.serial.includes("Webmin ready"), "ready");
    await room.api("login", { password });
    await idle();
    await collect();
    if (options.includes("--load")) {
        await load();
        return;
    }
    const reads = board.touch.reads,
        start = time();
    await room.advance(900);
    const elapsed = time() - start,
        poll = board.touch.reads - reads;
    const base = await collect();
    emit({
        label: "idle",
        elapsed,
        reads: poll,
        timing: summarize(base.events),
        heap: base.heap,
        stack: base.stack,
    });
    for (const ms of [20, 96]) {
        for (const phase of [0, 5, 10, 15, 20, 25, 30, 35, 40]) {
            const row = await press(ms, phase);
            if (ms === 96) {
                assert.equal(row.missed, 0);
                assert.equal(row.page, "handsets");
            }
        }
    }
    await page("home");
    const home = Buffer.from(board.pixels);
    const crossed = await contact("crossed", [
        [0, { x: 307, y: 75 }],
        [64, { x: 307, y: 98 }],
        [128, { x: 307, y: 75 }],
        [192, null],
    ]);
    assert.equal(crossed.page, "home");
    assert.ok(home.equals(board.pixels), "canceled gesture left marks on Home");
    for (const clients of [0, 1, 2]) {
        await page("settings");
        const viewers = async () => {
            const tasks = Array.from({ length: clients }, async (_, client) => {
                let tag = "";
                for (let i = 0; i < 5; ++i) {
                    const result = await room.http("/api/dial", null, { "If-None-Match": tag });
                    assert.ok([200, 304].includes(result.status));
                    tag = result.headers.etag;
                    await room.advance(client === 0 ? 40 : 120);
                }
            });
            await Promise.all(tasks);
        };
        const row = await contact("scroll" + clients, slide, viewers, 460);
        checkSwipe(row);
        if (clients === 0 && !plain) assert.equal(row.timing.commands, undefined);
    }
    const { revision, pages } = await room.api("buttons");
    const draft = JSON.stringify(pages).padEnd(16384, " ");
    const preview = async () => {
        const result = await room.api("buttons", { action: "preview", revision, draft });
        assert.ok(result.Home.length);
    };
    await press(20, 3, preview, "preview");
    await press(96, 4, preview, "preview");
    const snapshot = await room.api("dial");
    await room.api("buttons", { action: "apply", revision: "stale", draft }, 409);
    assert.equal((await room.api("dial")).dial.version, snapshot.dial.version);
    summary();
    console.log("Fixed-duration contact, owner, display and viewer trial complete.");
}
try {
    await run();
} finally {
    await room.stop();
}
// The simulated network has process-lifetime timers.
process.exit(0);

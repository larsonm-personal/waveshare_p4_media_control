// Optional detailed ESP-EMU artwork comparison. Never connects to a live room.
// node tests/migration/artwork.mjs EMULATOR MERGED_BIN [profile-id] [--short] [--inspect=folder]
import assert from "node:assert/strict";
import { openRoom, password } from "../standalone/board.mjs";
import { sample } from "./probe.mjs";

const [folder, image, ...options] = process.argv.slice(2);
const quick = options.includes("--short");
const inspect = options.find((arg) => arg.startsWith("--inspect="))?.slice("--inspect=".length);
const pixels = inspect ? await import("./artwork_pixels.mjs") : undefined;
const only = options.find((arg) => !arg.startsWith("--"));
const room = await openRoom(folder, image);
const { board } = room;
const modes = inspect
    ? ["normal", "no-labels", "wide", "pressure"]
    : ["normal", "ahead", "extra", "wide", "pressure", "partial"];
const targets = { receiver: [133, 133], tv: [333, 133], disc: [133, 333], shield: [333, 333] };
const picture = (frame) => frame.commands.find((row) => row[0] === "handset");
async function tap(x, y) {
    board.pointer({ x, y });
    board.pointer(null);
    await room.advance(560);
}
const pixelDiff = (left, right) => {
    let changed = 0,
        maxRow = 0;
    for (let y = 0; y < 466; y++) {
        let row = 0;
        for (let x = 0; x < 466; x++) {
            const i = 2 * (y * 466 + x);
            if (left[i] !== right[i] || left[i + 1] !== right[i + 1]) ++row;
        }
        maxRow = Math.max(row, maxRow);
        changed += row;
    }
    return { changed, maxRow };
};
// Sampled free bytes and largest blocks. The firmware minimum is cumulative
// across modes, so do not use it to attribute a low point to one drawing.
function pools({ internal, psram }) {
    return {
        internal: internal.free,
        internalBlock: internal.largest,
        psram: psram.free,
        psramBlock: psram.largest,
    };
}
const max = (a, b) => Math.max(a ?? 0, b);
function paths(width, height) {
    // Positions are image-space fractions. Use the same path for every mode.
    if (inspect) return pixels.inspectionPath(width, height);
    const moves = [];
    for (const [i, s] of (quick ? [1.5] : [1, 1.5, 2]).entries()) {
        const add = (kind, x, y) => moves.push([kind, { x: 0.5 + x / width, y: 0.5 + y / height, scale: s }]);
        add(i ? "zoom" : "center", 0, 0);
        for (const y of [-132, -88, -44, 0, 44, 88, 132]) add("forward", 0, y);
        for (const y of [82, 122, 74, 134, 82]) add("reverse", 0, y);
        for (const x of [-42, -24, -8, 8, 24, 42, 8, -8]) add("across", x, 0);
        for (const v of [-46, -28, 0, 28, 46]) add("diagonal", v, v);
    }
    return moves;
}
async function compare(profile, filter, revision) {
    const role = profile.device;
    const { profiles } = await room.api("remote-view", {});
    const layout = profiles[role];
    const { width, height } = layout.image;
    const gold = [];
    const checks = [];
    const position = (view) => room.api("remote-position", { role, revision, view });
    const moves = paths(width, height);
    // The Shield and LG centers can show only icons. Include their lettering.
    if (inspect && (role === "shield" || role === "tv"))
        moves.push(["footer", { x: 0.5, y: 0.98, scale: 1 }]);
    // The stock map sets the min button size. All variants face the same
    // fitted image, labels, zoom, clip and initial saved position.
    for (const mode of modes) {
        const rows = {};
        const memory = {};
        const fallback = mode === "pressure" || mode === "partial";
        // The web receipt precedes LVGL, and the last DSI scan can itself
        // trail the last flush. Include the slow uncached redraw. Measure
        // durations from the guest events, never from this settling budget.
        const positionDelay = fallback ? 560 : 365;
        let previous;
        const intake = async (name) => {
            const { state, events, heap } = await sample(room);
            if (name === "close") memory.closed = pools(heap);
            else {
                const current = pools(heap);
                memory.low ??= current;
                for (const key of Object.keys(current))
                    memory.low[key] = Math.min(memory.low[key], current[key]);
            }
            const row = (rows[name] ??= { count: 0 });
            ++row.count;
            for (const e of events) {
                if (["strip", "makeart", "ahead", "uncached", "parseart", "readmap"].includes(e.tag)) {
                    row[e.tag] = (row[e.tag] ?? 0) + 1;
                    row[e.tag + "Us"] = (row[e.tag + "Us"] ?? 0) + e.span;
                }
                if (["cache", "largest"].includes(e.tag)) row[e.tag] = e.value;
                if (["used", "waste", "closed"].includes(e.tag)) row[e.tag] = (row[e.tag] ?? 0) + 1;
            }
            const begin = events.find((e) => e.tag === "decision");
            const last = events.findLast((e) => e.tag === "last");
            const visible = picture(state.dial);
            const moved = visible && (!previous || visible.slice(1, 5).some((v, i) => v !== previous[i + 1]));
            const painting = events.findLast((e) => ["band", "strip", "uncached"].includes(e.tag));
            if (moved || painting) {
                assert.ok(last && (!painting || last.at >= painting.at), mode + " " + name + " unfinished");
                // At least two full 60 Hz scans after the completed flush.
                await room.advance(36);
            }
            previous = visible;
            if (begin && last && last.at > begin.at) row.worst = max(row.worst, last.at - begin.at);
            const down = events.find((e) => e.tag === "down");
            if (down && last && last.at > down.at) row.feedback = last.at - down.at;
            return state.dial;
        };
        await position(moves[0][1]);
        await tap(307, 75);
        memory.before = pools((await sample(room, false, mode)).heap);
        await tap(...targets[role]);
        const first = await intake("open");
        assert.equal(first.panel_role, role, JSON.stringify(first.commands.slice(-2)));
        assert.equal(rows.open.makeart, 1);
        assert.equal(
            rows.open.cache ?? 0,
            fallback ? 0 : (mode === "extra" ? 6 : 5) * 128 * 2 * (mode === "wide" ? 560 : 466),
        );
        if (fallback) assert.ok(rows.open.uncached);
        const origin = picture(first)[2];
        const total = fallback && !inspect ? Math.min(moves.length, 4) : moves.length;
        for (let i = 0; i < total; i++) {
            const [name, view] = moves[i];
            await position(view);
            await room.advance(positionDelay);
            const frame = await intake(name);
            const visible = picture(frame);
            assert.equal(visible[5], role);
            if (mode === "normal") gold.push({ visible, pixels: board.pixels.slice() });
            else {
                assert.deepEqual(visible, gold[i].visible);
                if (inspect) {
                    if (mode === "no-labels") gold[i].bare = board.pixels.slice();
                    else {
                        const seam = visible[2] - origin;
                        const stats = pixels.measure(gold[i].pixels, gold[i].bare, board.pixels, seam);
                        checks.push({ mode, i, name, ...stats });
                        if (mode === "wide") gold[i].wide = board.pixels.slice();
                        else gold[i].direct = board.pixels.slice();
                    }
                    continue;
                }
                const { changed, maxRow } = pixelDiff(board.pixels, gold[i].pixels);
                rows[name].pixels = max(rows[name].pixels, changed);
                rows[name].maxRow = max(rows[name].maxRow, maxRow);
                if (mode === "ahead" || mode === "extra")
                    assert.equal(changed, 0, role + " " + mode + " " + name + " " + i);
            }
        }
        // Exercise a real key after motion. Use the fitted public polygon,
        // not the original map, and compare all projected vertices.
        const key = layout.buttons.reduce((a, b) =>
            Math.abs(b.polygon[0][1] - height / 2) < Math.abs(a.polygon[0][1] - height / 2) ? b : a,
        );
        const [cx, cy] = [0, 1].map((i) => key.polygon.reduce((n, p) => n + p[i], 0) / key.polygon.length);
        await position({ x: cx / width, y: cy / height, scale: 1 });
        await room.advance(positionDelay);
        const [, left, top, w] = picture(await intake("return"));
        const project = ([x, y]) => [left + Math.round(x * (w / width)), top + Math.round(y * (w / width))];
        const [x, y] = project([cx, cy]);
        assert.ok(Math.hypot(x - 233, y - 233) < 210 && y > 103, "Selected key must be visible");
        board.pointer({ x, y });
        await room.advance(160);
        const held = await intake("hold");
        assert.deepEqual(
            picture(held)[6],
            key.polygon.map(project),
            profile.id + " pressed the wrong polygon",
        );
        board.pointer(null);
        await room.advance(240);
        await intake("release");
        await tap(137, 77);
        assert.equal((await intake("close")).page, "home");
        assert.equal(rows.close.closed, 1);
        const sum = (key) => Object.values(rows).reduce((total, row) => total + (row[key] ?? 0), 0);
        assert.equal(sum("readmap"), 0, "Reparsed key map");
        assert.equal(sum("ahead"), sum("used") + sum("waste"), "Unaccounted preparation");
        console.log("art", JSON.stringify({ name: profile.id, filter, width, height, mode, memory, rows }));
    }
    if (inspect) pixels.report(inspect, profile.id, filter, checks, gold);
}
try {
    await room.until(() => board.ready && board.serial.includes("Webmin ready"), "ready");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    const menu = await room.api("remote-settings", {});
    const chosen = menu.profiles.filter((p) => !only || p.id === only);
    assert.equal(chosen.length, only ? 1 : 6);
    let previous = menu.selected;
    for (const profile of chosen) {
        for (const filter of quick ? ["default"] : ["default", "custom"]) {
            // Each long comparison gets its own production setup window.
            if (profile !== chosen[0] || filter === "custom")
                await room.api("allow-pairing", { allow: true, password });
            const selected = structuredClone(menu.defaults);
            const choice = { profile: profile.id, revision: profile.revision, mode: "ip_only" };
            if (filter === "custom")
                choice.hide_tags =
                    profile.device === "disc"
                        ? ["numeric_keypad", "disc_specific"]
                        : ["broadcast_tv", "numeric_keypad"];
            selected.remotes[profile.device] = choice;
            const { dial } = await room.api("remote-settings", { previous, selected });
            previous = selected;
            await compare(profile, filter, dial.handsets.revision);
        }
    }
    console.log("Artwork comparison complete.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-760));
    process.exit(1);
}

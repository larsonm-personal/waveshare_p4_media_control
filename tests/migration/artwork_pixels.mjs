// Offline inspection of RGB565 scanout from the P4 timing build.
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const side = 466;
const radius = side / 2;
const inside = (x, y) => (x + 0.5 - radius) ** 2 + (y + 0.5 - radius) ** 2 <= radius ** 2;
const value = (frame, i) => frame[2 * i] | (frame[2 * i + 1] << 8);
const rgb = (p) =>
    [p >> 11, (p >> 5) & 63, p & 31].map((c, i) => Math.round((255 * c) / (i === 1 ? 63 : 31)));

export function inspectionPath(width, height) {
    const moves = [];
    for (const scale of [1, 1.5, 2]) {
        const add = (name, x, y) => moves.push([name, { x: 0.5 + x / width, y: 0.5 + y / height, scale }]);
        add("center", 0, 0);
        add("forward", 0, 132);
        add("across", -24, 0);
        add("diagonal", 46, 46);
    }
    return moves;
}

// Compare the stock picture against the same render with just its glyphs omitted.
// Count the pixels a label actually paints, including antialiased edges.
export function measure(stock, bare, candidate, offset) {
    for (const frame of [stock, bare, candidate]) assert.equal(frame.length, side * side * 2);
    const stats = {
        changed: 0,
        visible: 0,
        labels: 0,
        labelChanges: 0,
        maxDelta: 0,
        maxLabelDelta: 0,
        seamRun: 0,
    };
    for (let y = 0; y < side; ++y) {
        const seam = (y - offset) % 128 === 0 || (y + 1 - offset) % 128 === 0;
        let run = 0;
        for (let x = 0; x < side; ++x) {
            const i = y * side + x;
            const a = value(stock, i);
            const b = value(candidate, i);
            if (a !== b) ++stats.changed;
            if (!inside(x, y)) continue;
            const label = a !== value(bare, i);
            if (label) ++stats.labels;
            if (a === b) {
                run = 0;
                continue;
            }
            ++stats.visible;
            if (seam) stats.seamRun = Math.max(stats.seamRun, ++run);
            const other = rgb(b);
            const delta = Math.max(...rgb(a).map((c, channel) => Math.abs(c - other[channel])));
            stats.maxDelta = Math.max(stats.maxDelta, delta);
            if (label) {
                ++stats.labelChanges;
                stats.maxLabelDelta = Math.max(stats.maxLabelDelta, delta);
            }
        }
    }
    return stats;
}

// Write a single RGB PNG with the existing Node runtime, without a browser.
function chunk(type, data) {
    const bytes = Buffer.alloc(12 + data.length);
    bytes.writeUInt32BE(data.length);
    bytes.write(type, 4);
    data.copy(bytes, 8);
    bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), bytes.length - 4);
    return bytes;
}
function sheet(file, { pixels, bare, wide, direct }) {
    // Stock, wide, direct, then both differences from stock. Glyph changes
    // are yellow. Other changes are red, regardless of their magnitude.
    const header = Buffer.alloc(13);
    header.writeUInt32BE(5 * side);
    header.writeUInt32BE(side, 4);
    header[8] = 8;
    header[9] = 2;
    const stride = 1 + 5 * side * 3;
    const rows = Buffer.alloc(side * stride);
    for (let y = 0; y < side; ++y) {
        for (let x = 0; x < side; ++x) {
            if (!inside(x, y)) continue;
            const i = y * side + x;
            const p = value(pixels, i);
            const put = (slot, color) => rows.set(color, y * stride + 1 + (slot * side + x) * 3);
            put(0, rgb(p));
            for (const [slot, frame] of [
                [1, wide],
                [2, direct],
            ]) {
                const q = value(frame, i);
                put(slot, rgb(q));
                if (p !== q) put(slot + 2, p !== value(bare, i) ? [255, 220, 0] : [255, 55, 55]);
            }
        }
    }
    writeFileSync(
        file,
        Buffer.concat([
            Buffer.from("89504e470d0a1a0a", "hex"),
            chunk("IHDR", header),
            chunk("IDAT", deflateSync(rows)),
            chunk("IEND", Buffer.alloc(0)),
        ]),
    );
}

export function report(folder, id, filter, checks, gold) {
    assert.match(id, /^[a-z0-9-]+$/);
    assert.ok(
        checks.some((r) => r.labels > 0),
        "No visible label pixels. Check timing image.",
    );
    mkdirSync(folder, { recursive: true });
    const stem = join(folder, id + "-" + filter);
    writeFileSync(stem + ".json", JSON.stringify(checks, null, 2) + "\n");
    const frames = new Set();
    for (const mode of ["wide", "pressure"]) {
        const rows = checks.filter((r) => r.mode === mode);
        for (const key of ["visible", "maxDelta", "maxLabelDelta", "seamRun"]) {
            const worst = rows.reduce((a, b) => (b[key] > a[key] ? b : a));
            if (worst[key] || key === "visible") frames.add(worst.i);
        }
    }
    for (const i of frames) sheet(stem + "-" + i + ".png", gold[i]);
    console.log("Inspection", id, filter, checks.length, "comparisons", frames.size, "sheets");
}

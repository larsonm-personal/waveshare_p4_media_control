// Synthetic media only. The P4 owns both encrypted endpoints, the
// capture batch, matching, test decisions, recording and assignments.
import { crc32 } from "node:zlib";
import assert from "node:assert/strict";

export function pack(extra = 0, external = false) {
    const u16 = (n) => {
        const b = Buffer.alloc(2);
        b.writeUInt16LE(n);
        return b;
    };
    const u32 = (n) => {
        const b = Buffer.alloc(4);
        b.writeUInt32LE(n);
        return b;
    };
    const name = (text) => Buffer.concat([u16(Buffer.byteLength(text)), Buffer.from(text)]);
    const keys = ["Info", "Menu", "Guide", "Play", "Mute"];
    function family(path, ids, labels = []) {
        const parts = [name(path), u16(ids.length)];
        for (const id of ids) {
            const aliases = labels[id] ?? [keys[id] ?? "K" + id];
            parts.push(
                u16(3),
                u16(500),
                u16(700 + 700 * id),
                u16(500),
                u16(aliases.length),
                ...aliases.map(name),
            );
        }
        return Buffer.concat(parts);
    }
    const rows = [
        u32(3 + extra + (external ? 2 : 0)),
        family("TV/Luma/Arc", [0, 1, 2, 3]),
        // The larger fixture needs a second question after Guide.
        family("TV/Luma/Glow", external ? [0, 1, 2, 4] : [0, 1, 4], { 2: ["GUIDE"] }),
        family("TV/Vale/Peak", [0, 1, 3]),
    ];
    if (external) {
        // Same short name and timings, different brands and unknown aliases.
        rows.push(family("TV/Orca/Sea", [0, 1], [["View", "Stats"], ["List"]]));
        rows.push(family("TV/Sand/Sea", [0, 1], [[""], ["Options"]]));
    }
    // Keep a full scan in flight across the dial press and release.
    const unrelated = Array.from({ length: 13 }, (_, i) => i + 2);
    for (let i = 0; i < extra; i++) rows.push(family("TV/Other/" + i, unrelated));
    const bytes = Buffer.concat(rows);
    return Buffer.concat([
        Buffer.from("OIRRAW0131929ce275a9addc79d13ef3ca559974ff89e4ecGPL-2.0\0"),
        u32(bytes.length),
        u32(crc32(bytes)),
        bytes,
    ]);
}

export async function settle(room, page) {
    const start = room.chip.emulated_us();
    while (["Identify remote", "Learn one button"].includes(page.title)) {
        assert.ok(room.chip.emulated_us() - start < 30_000_000, "Receiver did not finish");
        await room.advance(120);
        page = await room.api("ir-learning", { action: "status" });
    }
    assert.ok(page.active);
    assert.doesNotMatch(page.detail, /Receiver stopped/, room.board.serial.slice(-900));
    return page;
}

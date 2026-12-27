// Only the open display monitor requests pixels. Closing it drops queued reads.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { setImmediate } from "node:timers/promises";
import { runInNewContext } from "node:vm";

const source = new URL("../../../desktop/room_pc/web/live.js", import.meta.url);
const info = { open: false };
const context = { createImageData: () => ({}) };
const canvas = { width: 1, height: 1, style: {}, getContext: () => context };
const nodes = { boardInfo: info, panelSurface: canvas, panelStatus: {} };
const painted = [];
let reads = 0,
    finish;
const refresh = runInNewContext(readFileSync(source, "ascii") + "\nbindPanelMonitor()", {
    el: (id) => nodes[id],
    fetch(url) {
        assert.equal(url, "/api/panel");
        reads++;
        return new Promise((resolve) => {
            finish = (pixel) => resolve({ ok: true, arrayBuffer: () => Uint8Array.of(pixel, 0).buffer });
        });
    },
    paintPanel: (_context, _image, bytes) => painted.push(bytes[0]),
});

await refresh();
assert.equal(reads, 0);
info.open = true;
const opened = info.ontoggle();
await refresh();
await refresh();
assert.equal(reads, 1);
finish(1);
await setImmediate();
assert.equal(reads, 2);
finish(2);
await opened;
assert.deepEqual(painted, [1, 2]);

const delayed = refresh();
await refresh();
info.open = false;
await info.ontoggle();
finish(3);
await delayed;
assert.equal(reads, 3);
assert.deepEqual(painted, [1, 2]);
assert.equal(canvas.style.visibility, "hidden");

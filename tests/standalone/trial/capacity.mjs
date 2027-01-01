// Compare equivalent points in a cycle. The lifetime low watermark is
// diagnostic only. Comparing that value across time would confuse a single
// large transient allocation with a leak.
import assert from "node:assert/strict";

const warmup = 4;
const width = 6;
const limits = [
    ["internalFree", 8192, 0.04],
    ["internalLargest", 16384, 0.18],
    ["psramFree", 98304, 0.005],
    ["psramLargest", 524288, 0.04],
];

function median(samples, field) {
    const values = samples.map((sample) => sample[field]).sort((a, b) => a - b);
    return Math.floor((values[width / 2 - 1] + values[width / 2]) / 2);
}

export class Capacity {
    #count = 0;
    #window = [];
    #declines = new Map();
    #falling = new Map();
    baseline;
    current;

    observe(sample) {
        for (const [field] of limits)
            assert.ok(Number.isSafeInteger(sample[field]) && sample[field] > 0, field);
        if (++this.#count <= warmup) return "warmup";
        this.#window.push(sample);
        if (this.#window.length < width) return this.baseline ? "steady" : "baseline";
        const previous = this.current;
        this.current = Object.fromEntries(limits.map(([k]) => [k, median(this.#window, k)]));
        this.#window = [];
        if (!this.baseline) {
            this.baseline = this.current;
            return "baseline";
        }
        for (const [key, bytes, ratio] of limits) {
            const delta = this.baseline[key] - this.current[key];
            const count =
                delta > Math.max(bytes, ratio * this.baseline[key]) ? (this.#declines.get(key) ?? 0) + 1 : 0;
            this.#declines.set(key, count);
            assert.ok(count < 2, key + " sustained loss of " + delta + " bytes");
        }
        // Smaller leaks can hide under a one-time change in working set.
        // Compare consecutive non-overlapping medians as a separate check.
        for (const [key, minimum] of [
            ["internalFree", 256],
            ["psramFree", 2048],
        ]) {
            const drop = previous[key] - this.current[key];
            const count = drop >= minimum ? (this.#falling.get(key) ?? 0) + 1 : 0;
            this.#falling.set(key, count);
            assert.ok(count < 4, key + " fell in four consecutive windows");
        }
        return "steady";
    }
}

export async function sampleHeap(room, index) {
    const id = index % 256;
    const offset = room.board.serial.length;
    const pattern = new RegExp("Trial heap " + id + " ([0-9 ]+)[\\r\\n]");
    room.trial([0, 72, id]);
    const line = () => pattern.exec(room.board.serial.slice(offset));
    await room.until(line, "trial heap reading (requires PUCK_NETWORK_TRIAL)", 3500);
    const values = line()[1].trim().split(/\s+/).map(Number);
    assert.equal(values.length, 8);
    const [
        internalFree,
        internalLargest,
        internalLow,
        internalBlocks,
        psramFree,
        psramLargest,
        psramLow,
        psramBlocks,
    ] = values;
    return {
        internalFree,
        internalLargest,
        internalLow,
        internalBlocks,
        psramFree,
        psramLargest,
        psramLow,
        psramBlocks,
    };
}

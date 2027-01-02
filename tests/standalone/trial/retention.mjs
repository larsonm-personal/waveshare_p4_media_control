import assert from "node:assert/strict";

// The first dashboard read pays any one-time cache cost. Compare only
// identical visits after that. PSRAM also holds transient TCP state.
export function checkRetention(visits, step = "lease") {
    assert.equal(visits.length, 4);
    for (const sample of visits) {
        for (const field of [
            "internalFree",
            "internalBlocks",
            "internalLargest",
            "psramFree",
            "psramLargest",
        ])
            assert.ok(Number.isSafeInteger(sample[field]) && sample[field] > 0, field);
    }
    const repeated = visits
        .slice(1)
        .every(
            (sample, i) =>
                sample.internalBlocks > visits[i].internalBlocks &&
                sample.internalFree < visits[i].internalFree,
        );
    const first = visits[0];
    const last = visits.at(-1);
    assert.ok(
        !repeated,
        "Internal allocations grew on every " +
            step +
            ": +" +
            (last.internalBlocks - first.internalBlocks) +
            " blocks, " +
            (first.internalFree - last.internalFree) +
            " bytes retained",
    );
}

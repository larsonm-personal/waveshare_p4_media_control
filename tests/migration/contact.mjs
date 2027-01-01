import assert from "node:assert/strict";

// The interactive panel deliberately latches reports for >=50 ms. For a
// fixed-duration contact, offer real pin edges at the requested guest
// times, including releases which overtake an unread down report.
export async function trackContact(room, actions, during, settle = 350, onFrame) {
    const { board, chip } = room;
    const time = () => chip.emulated_us();
    const original = board.input,
        scan = board.scan;
    const before = Buffer.from(board.pixels);
    const stride = 466 * 2;
    const zero = time(),
        observations = [],
        samples = [],
        overwritten = [];
    let first,
        center,
        reads = board.touch.reads,
        changed = 0;
    board.input = function (now) {
        if (observations.length < actions.length && now - zero >= actions[observations.length][0] * 1000) {
            // Record the time of the report that was displaced, not its replacement.
            if (board.touch.unread) overwritten.push(observations.at(-1) ?? null);
            const [, point] = actions[observations.length];
            board.touch.unread = false;
            board.nextAt = 0;
            board.pointer(point);
            observations.push(now - zero);
        }
        original.call(board, now);
    };
    board.scan = function (event) {
        scan.call(board, event);
        if (!event.rows) return;
        const start = event.rows.y * stride,
            end = start + event.rows.pixels.length;
        if (!before.subarray(start, end).equals(event.rows.pixels)) {
            first ??= time() - zero;
            // The Home shortcut is near the top. A change on the center
            // scanline independently measures the page reached on release.
            const row = 233 * stride;
            if (
                center === undefined &&
                start <= row &&
                row < end &&
                !before
                    .subarray(row, row + stride)
                    .equals(event.rows.pixels.subarray(row - start, row - start + stride))
            )
                center = time() - zero;
            if (!samples.length || samples.at(-1)[0] !== board.frames) {
                samples.push([board.frames, time() - zero]);
                onFrame?.(samples.at(-1)[1]);
            }
            before.set(event.rows.pixels, start);
            ++changed;
        }
    };
    try {
        await Promise.all([room.advance(actions.at(-1)[0] + settle), during?.()]);
    } finally {
        board.input = original;
        board.scan = scan;
    }
    assert.equal(observations.length, actions.length);
    reads = board.touch.reads - reads;
    return {
        observations,
        missed: overwritten.length,
        overwritten,
        reads,
        first,
        center,
        changed,
        frames: samples.length,
        maxGap:
            samples.length > 1
                ? Math.max(...samples.slice(1).map((r, i) => r[1] - samples[i][1]))
                : undefined,
    };
}

// Keep the local gesture identical under an equipment and a browser stall.
export async function settingsSwipe(room, during) {
    const slide = Array.from({ length: 10 }, (_, i) => [40 * i, { x: 232, y: 315 - 17 * i }]);
    slide.push([400, null]);
    const scroll = await trackContact(room, slide, during);
    // A press ring is insufficient. Require movement on the center row,
    // all ten positions and the release.
    assert.ok(scroll.center, "Settings did not scroll");
    assert.equal(scroll.missed, 0, "missed local sample");
    assert.equal(scroll.reads, slide.length, "expected each contact and the release");
    assert.equal(room.board.touch.unread, false);
    return scroll;
}

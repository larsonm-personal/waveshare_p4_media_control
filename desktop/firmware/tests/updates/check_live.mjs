// Compare local touch and GPIO with completed gestures sent through HTTPS.
import assert from "node:assert/strict";
import "../../../../modules/local_admin/tests/check_knob.mjs";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    command,
    until,
    see,
    frames,
    expectFrame,
    inputVersion,
    send,
    share,
} from "./live_board.mjs";

try {
    share();
    send("turn 1", 403, "1");
    until(() => frames().length >= 2, "advancing playback");
    expectFrame(() => tap(233, 233), /Play/);
    const paused = frames().length;
    wait(1200);
    assert.equal(frames().length, paused, "Unchanged display resent");
    expectFrame(() => board.turn(-1), /-32\.5/);
    expectFrame(() => tap(233, 411), /Blu-ray/);
    const scenes = JSON.parse(frames().at(-1)[1]);
    assert.ok(
        scenes.some((cmd) => cmd[0] === "text" && cmd[4].includes("\uf293")),
        "Phone scene should carry the original LVGL Bluetooth symbol",
    );
    expectFrame(() => tap(233, 411), /Screen off/);
    board.turn(-9);
    wait(650);
    assert.equal(JSON.parse(frames().at(-1)[1]).find((c) => c[0] === "list")[5], 180);
    expectFrame(() => tap(233, 323), /Plug A/);
    expectFrame(() => tap(233, 143), /Link outlet/);
    command("unplug");
    see(/OTA state room/);
    assert.match(board.serial, /OTA live-end \d+ frames [1-9]\d* unchanged/);
    assert.match(board.serial, /OTA LAN closed/);
    assert.equal(board.serial.match(/Sent Play\/Pause to Shield/g)?.length, 1);
    console.log(board.serial.match(/^OTA (frame|live-end) .+$/gm).join("\n"));
    const count = frames().length;
    tap(233, 411);
    assert.equal(frames().length, count);
    restart();
    share(true);
    expectFrame(() => send("touch 233 233 233 233"), /Play/);
    for (const bad of ["turn 0", "turn 7", "turn -7", "turn 1x", "turn 25"]) send(bad, 400);
    send("touch 233 233 466 233", 400);
    // The local half-step above changed the receiver before the P4 reset.
    assert.match(board.serial, /OTA equipment restored/);
    expectFrame(() => send("turn -1"), /-33\.0/);
    const beforeTurn = inputVersion();
    expectFrame(() => send("turn -6"), /-36\.0/);
    const acknowledged = [...board.serial.matchAll(/^OTA input-status 204 (\d+)/gm)].at(-1)[1];
    assert.equal(acknowledged, inputVersion());
    send("turn 1", 409, beforeTurn);
    expectFrame(() => send("turn 6", 204, acknowledged), /-33\.0/);
    const old = inputVersion();
    expectFrame(() => tap(233, 411), /Blu-ray/);
    send("touch 233 233 233 233", 409, old); // No accidental All off.
    expectFrame(() => send("touch 233 411 233 411"), /Screen off/);
    board.pointer({ x: 233, y: 143 });
    wait(200);
    send("turn -1", 409);
    board.pointer(null);
    wait(1000);
    // A mouse-wheel tick over the center is a short swipe. Acknowledge
    // the new list position so queued ticks can use the correct version.
    expectFrame(() => send("touch 233 243 233 223"), /Screen off/);
    const swipeTag = [...board.serial.matchAll(/^OTA input-status 204 (\d+)/gm)].at(-1)[1];
    assert.equal(swipeTag, inputVersion());
    assert.equal(JSON.parse(frames().at(-1)[1]).find((c) => c[0] === "list")[5], 20);
    expectFrame(() => send("touch 233 283 233 183", 204, swipeTag), /Switches/);
    assert.equal(JSON.parse(frames().at(-1)[1]).find((c) => c[0] === "list")[5], 120);
    expectFrame(() => send("touch 233 323 233 83"), /Restore defaults/);
    expectFrame(() => tap(233, 323), /Restore defaults\?/);
    send("touch 233 263 233 263", 403);
    assert.doesNotMatch(board.serial, /OTA wheel cleared|OTA state reboot/);
    tap(233, 23); // Only the local panel owns the Stop button.
    see(/OTA state room/);
    assert.match(board.serial, /OTA LAN closed/);
    console.log(
        "Local opt-in, HTTPS tap, knob, drag, stale input, touch priority, reset refusal and local stop passed.",
    );
    for (const stop of ["lastseconds", "switchwifi"]) {
        restart();
        share(true);
        command(stop);
        see(/OTA state room/);
        assert.match(board.serial, /OTA LAN closed/);
    }
    console.log("Live HTTPS, nested menus, stop, expiry and station changes passed.");
} finally {
    chip.free();
}

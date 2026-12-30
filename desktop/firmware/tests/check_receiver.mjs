import assert from "node:assert/strict";
import { openBoard } from "./test_board.mjs";

const { chip, board, wait, tap, sample, compareNative } = await openBoard(process.argv.slice(2));
function expectLog(pattern, from = 0) {
    for (let i = 0; i < 55 && !pattern.test(board.serial.slice(from)); ++i) wait(100);
    assert.match(board.serial.slice(from), pattern);
    wait(175); // Let the panel scan out the new pixels.
}
function receiver(reply, pattern) {
    const from = board.serial.length;
    chip.uart_input(new TextEncoder().encode(reply + "\n"));
    expectLog(pattern, from);
    return from;
}
function firstTime(pattern) {
    const match = board.serial.match(new RegExp("OUTPUT \\[(\\d+) ms\\] LOOPBACK +" + pattern.source));
    assert.ok(match, "Missing timestamp for " + pattern);
    return Number(match[1]);
}

try {
    const disc = /Denon on, BD, -42\.5 dB, unmuted/;
    const player = /Denon on, MPLAY, -43\.0 dB, muted/;
    const signal = /Denon signal PCM 48 kHz, HDMI in 2160p, out 1080p/;
    const missing = /Denon signal unavailable/;
    // Capture the first zone before the following diagnostics poll. A
    // fixed 175 ms settle can miss this frame on a faster build.
    for (let i = 0; i < 550 && !disc.test(board.serial); ++i) wait(10);
    assert.match(board.serial, disc);
    wait(70);
    assert.doesNotMatch(board.serial, signal);
    sample("zone");
    expectLog(signal);
    const start = firstTime(/Reading Denon main zone/);
    assert.ok(firstTime(disc) < firstTime(signal));
    console.log(
        "First zone %d ms, signal %d ms after dispatch (emulated).",
        firstTime(disc) - start,
        firstTime(signal) - start,
    );
    assert.match(board.serial, /CST9217: Resolution X: 466, Y: 466/);
    assert.ok(board.ready);
    sample("disc");
    const home = Buffer.from(board.pixels);
    tap(233, 233);
    board.turn(3);
    wait(250);
    sample("k 3");
    assert.ok(home.equals(board.pixels), "Read-only Home changed on a media gesture");

    receiver("slow", /Main zone reply held/);
    sample("hold");
    tap(233, 411);
    // Reveal Video format. Smooth scrolling takes three detents per row.
    board.turn(-6);
    wait(300);
    sample("k -6");
    assert.doesNotMatch(board.serial, player, "Settings must scroll before the held reply arrives");
    const settings = Buffer.from(board.pixels);
    assert.ok(!settings.equals(home));
    expectLog(player);
    expectLog(missing);
    sample("release");
    assert.ok(settings.equals(board.pixels), "The reply moved the list");
    tap(233, 411);
    assert.ok(!home.equals(board.pixels));
    const muted = Buffer.from(board.pixels);

    // The real HTTP server has received the diagnostics request. Its reply
    // is still pending while the first BD frame reaches the panel.
    const held = receiver("signal", /Signal reply held/);
    assert.match(board.serial.slice(held), disc);
    assert.doesNotMatch(board.serial.slice(held), signal);
    sample("zone");
    assert.ok(!home.equals(board.pixels) && !muted.equals(board.pixels));
    expectLog(signal, held);
    sample("disc");
    assert.ok(home.equals(board.pixels));

    // A good diagnostics response for BD must never appear on MPLAY.
    const change = receiver("change", player);
    assert.match(board.serial.slice(change), disc);
    assert.match(board.serial.slice(change), missing);
    assert.doesNotMatch(board.serial.slice(change), signal);
    sample("player");
    assert.ok(muted.equals(board.pixels));

    // A pair of clicks during a zone read replaces the pending follow-up.
    // Only the last selection should reach the server.
    const pending = receiver("slow", /Main zone reply held/);
    chip.uart_input(new TextEncoder().encode("signal\nstandby\n"));
    expectLog(/Denon standby/, pending);
    assert.doesNotMatch(board.serial.slice(pending), /Signal reply held|Denon signal|Denon on, BD/);
    sample("standby");
    receiver("lost", /Denon unavailable/);
    sample("lost");
    receiver("disc", signal);
    sample("disc");
    assert.ok(home.equals(board.pixels));
    receiver("timeout", /Denon unavailable/);
    sample("timeout");
    receiver("disc", signal);
    sample("disc");
    assert.ok(home.equals(board.pixels));
    testPlayers(home, muted, missing);
    assert.doesNotMatch(board.serial, /Guru Meditation|assert failed|abort\(\)|OUTPUT .* Sent /);
    compareNative();
    console.log(
        "Read-only board passed. %d touch reports, %d direction pulses.",
        board.touch.reads,
        board.pulses,
    );
} catch (error) {
    console.error(board.serial.slice(-1600));
    throw error;
} finally {
    chip.free();
}

function testPlayers(home, muted, missing) {
    receiver("movie", /Disc position on BD/);
    sample("movie");
    const movie = Buffer.from(board.pixels);
    assert.ok(!home.equals(movie));
    receiver("paused", /Cast paused on MPLAY ignored/);
    sample("paused");
    wait(1100);
    assert.ok(movie.equals(board.pixels), "Unrelated Cast report changed the disc or its clock");

    receiver("player", missing);
    sample("player");
    assert.ok(muted.equals(board.pixels), "Disc position survived an input switch");
    receiver("cast", /Cast playing on MPLAY/);
    sample("cast");
    const playing = Buffer.from(board.pixels);
    wait(1000);
    sample("wait 1000");
    assert.ok(!playing.equals(board.pixels), "A running player with a known rate should advance");

    receiver("paused", /Cast paused on MPLAY/);
    sample("paused");
    const paused = Buffer.from(board.pixels);
    wait(1200);
    assert.ok(paused.equals(board.pixels), "A paused report must hold its time");
    tap(233, 411);
    tap(233, 323); // Video format on the previously scrolled list.
    tap(233, 411);
    assert.ok(!paused.equals(board.pixels), "Hiding video should also hide the player codec");
    tap(233, 411);
    tap(233, 323);
    tap(233, 411);
    assert.ok(paused.equals(board.pixels));
    receiver("live", /Cast live on MPLAY/);
    sample("live");
    assert.ok(!paused.equals(board.pixels));
    receiver("inactive", /Cast HDMI inactive/);
    sample("inactive");
    assert.ok(muted.equals(board.pixels), "Inactive HDMI must hide the player, including the codec");

    const lastReport = receiver("paused", /Cast paused on MPLAY/);
    sample("paused");
    wait(6200);
    assert.match(board.serial.slice(lastReport), /Player report expired/);
    // The board polls the receiver independently while the single player report expires.
    sample("wait 3000", "player", "wait 3000");
    assert.ok(muted.equals(board.pixels), "Player expiry must leave the fresh main zone visible");
}

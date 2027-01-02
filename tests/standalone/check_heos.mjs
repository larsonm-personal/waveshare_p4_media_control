// A receiver can answer zone requests while its HEOS service is starting.
// Keep one station and one saved receiver throughout these comparisons.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { player } from "./heos.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";
import { captureActions } from "./capture.mjs";

const [folder, image] = process.argv.slice(2);
const host = "192.0.2.10";
const denon = await receiver();
const setup = {};
const music = await player(host, setup);
const link = outage(music.server);
const room = await openRoom(folder, image, {
    route: (ip, port) => (ip === host ? { 8080: denon.target, 1255: music.target }[port] : undefined),
});
const record = captureActions(room);
const event = (v) => v.denonRecording?.heos?.last;
const seen = (state) => inspect(room, state, (v) => event(v)?.state === state);

async function finish() {
    const view = await room.api("state");
    assert.equal(view.denonRecording.phase, "recording");
    assert.ok(view.denonRecording.count > 0);
    assert.equal(view.readings.denon.db, -45);
    assert.deepEqual(denon.state.writes, []);
    await record("finish");
    const capture = await record("download");
    assert.ok(!capture.text.includes("private-title") && !capture.text.includes(host));
    const events = capture.text
        .trim()
        .split("\n")
        .flatMap((line) => JSON.parse(line).heos);
    assert.ok(events.length <= 256);
    assert.ok(events.every((v, i) => i === 0 || events[i - 1].at_ms <= v.at_ms));
    await record("discard");
    return events;
}

const position = (n) => inspect(room, "current HEOS position " + n, (v) => event(v)?.position_ms === n);
async function discovery() {
    await link.stop();
    await record("start-heos");
    const gap = await seen("UNAVAILABLE");
    await link.start();
    const late = await position(500);
    assert.equal(gap.denonRecording.heos.health, "unavailable");
    assert.equal(late.denonRecording.heos.health, "observing");
    assert.ok(event(gap).at_ms < event(late).at_ms);
    assert.equal(event(late).state, "PAUSED");
    const events = await finish();
    assert.equal(events.filter((v) => v.state === "UNAVAILABLE").length, 1);

    for (const [hold, state] of [
        ["list", "LIST_TIMEOUT"],
        ["state", "STATE_TIMEOUT"],
    ]) {
        setup.hold = hold;
        await record("start-heos");
        const missing = await seen(state);
        assert.equal(event(missing).position_ms, undefined);
        delete setup.hold;
        await position(500);
        await finish();
    }
    setup.ip = "192.0.2.99";
    const index = music.requests.length;
    await record("start-heos");
    await seen("NO_MATCH");
    assert.deepEqual(music.requests.slice(index), ["player/get_players"]);
    delete setup.ip;
    const fresh = await position(500);
    const polls = music.requests.filter((n) => n === "player/get_play_state").length;
    await room.advance(10000);
    const still = await room.api("state");
    assert.deepEqual(event(still), event(fresh));
    assert.ok(music.requests.filter((n) => n === "player/get_play_state").length > polls);
    await finish();
    console.log(
        "HEOS recovered from late startup, unanswered list or state and wrong address. A pause kept its event time.",
    );
}

async function reports() {
    setup.state = "play";
    await record("start-heos");
    const first = await position(500);
    assert.equal(event(first).state, "PLAYING");
    const contacts = link.connections;
    await room.advance(10500);
    const quiet = await room.api("state");
    assert.ok(quiet.denonRecording.count > first.denonRecording.count);
    assert.equal(link.connections, contacts);
    assert.equal(event(quiet).state, "PLAYING");
    assert.equal(event(quiet).position_ms, undefined);
    assert.ok(music.progress(1900));
    await position(1900);

    setup.silent = true;
    await seen("UNAVAILABLE");
    delete setup.silent;
    Object.assign(setup, { pid: 45, position: 4900, state: "pause" });
    await position(4900);
    const before = music.requests.length;
    music.interruptProgress();
    await seen("UNAVAILABLE");
    Object.assign(setup, { pid: 72, position: 8200 });
    const fresh = await position(8200);
    assert.equal(event(fresh).state, "PAUSED");
    assert.deepEqual(music.requests.slice(before, before + 4), [
        "player/get_players",
        "system/register_for_change_events",
        "player/get_play_state",
        "player/get_now_playing_media",
    ]);
    const events = await finish();
    assert.equal(events.filter((v) => v.state === "UNAVAILABLE").length, 2);
    console.log(
        "A silent connection and a split packet each left one gap. Both new player IDs appeared in the same capture.",
    );
}

async function transitions() {
    setup.state = "pause";
    await record("start-heos");
    await position(8200);
    music.state("play");
    const resumed = event(await seen("PLAYING"));
    assert.equal(resumed.position_ms, undefined, "Resume reused the paused clock");
    music.progress(0, 0);
    const live = event(await position(0));
    assert.equal(live.duration_ms, undefined, "Unknown duration was reported as zero");
    music.state("stop");
    music.progress(9700);
    await seen("STOPPED");
    await room.advance(600);
    const stopped = event(await room.api("state"));
    assert.equal(stopped.state, "STOPPED");
    assert.equal(stopped.position_ms, undefined, "Progress after Stop revived the clock");
    const events = await finish();
    assert.ok(!events.some((v) => v.state === "STOPPED" && v.position_ms !== undefined));

    setup.holdMedia = true;
    const count = () => music.requests.filter((v) => v === "player/get_now_playing_media").length;
    const before = count();
    await record("start-heos");
    await seen("PAUSED");
    await room.until(() => count() > before, "first HEOS metadata query");
    music.change();
    music.change();
    await inspect(room, "second HEOS change", (v) => event(v)?.media_revision === 2);
    music.media(17); // Reply to the first track, after two changes.
    await room.until(() => count() > before + 1, "coalesced HEOS metadata query");
    await room.advance(500);
    const waiting = event(await room.api("state"));
    assert.equal(waiting.source_id, undefined, "Old media attached to a different track");
    assert.equal(count(), before + 2);
    music.media(29);
    await inspect(room, "current HEOS source", (v) => event(v)?.source_id === 29);
    const updates = await finish();
    assert.ok(!updates.some((v) => v.media_revision && v.source_id === 17));
    delete setup.holdMedia;
    console.log("Resume and Stop retired old positions. Only the current HEOS track supplied a source.");
}

async function stopCases() {
    for (const end of ["discard", "finish", "route", "watch", "logout"]) {
        setup.hold = "list";
        await record("start-heos");
        await seen("LIST_TIMEOUT");
        if (end === "logout") await room.api("logout", {});
        else if (end === "watch") await room.api("watch", { active: false });
        else if (end === "route") {
            denon.state.input = "MPLAY";
            await inspect(
                room,
                "HEOS retired on input change",
                (v) => v.denonRecording?.heos?.active === false,
            );
        } else await record(end);
        const count = link.connections;
        await room.advance(7200);
        assert.equal(link.connections, count, end + " must cancel retries");
        if (end === "watch") await room.api("watch", { active: true });
        if (end === "logout") {
            await room.api("login", { password });
            assert.equal((await room.api("state")).denonRecording, undefined);
        } else if (end !== "discard") await record("discard");
    }
    delete setup.hold;
    await record("start-heos");
    await position(8200);
    await room.advance(61000);
    const finished = (await room.api("state")).denonRecording;
    assert.equal(finished.phase, "ready");
    assert.equal(finished.heos.health, "ended");
    const requests = music.requests.length;
    await room.advance(9000);
    assert.equal(music.requests.length, requests);
    await record("discard");
    assert.deepEqual(denon.state.writes, []);
    console.log(
        "Discard, finish, input change, watch-off, logout and recording expiry stopped the observer.",
    );
}

try {
    await room.until(() => room.board.serial.includes("Webmin ready"), "startup");
    await room.api("login", { password });
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    await room.operation("denon", { host, model: denon.state.model });
    await inspect(room, "receiver", (v) => v.readings.denon?.db === -45);
    await discovery();
    await reports();
    await transitions();
    await stopCases();
    process.exit(0);
} catch (error) {
    console.error(error, room.board.serial.slice(-650));
    process.exit(1);
}

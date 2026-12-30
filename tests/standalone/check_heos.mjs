// A receiver can answer zone requests while its HEOS service is starting.
// Keep one station and one saved receiver throughout these comparisons.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { player } from "./heos.mjs";
import { inspect, outage } from "./outage.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image] = process.argv.slice(2);
const host = "192.0.2.10";
const denon = await receiver();
const setup = {};
const music = await player(host, setup);
const link = outage(music.server);
const room = await openRoom(folder, image, {
    route: (ip, port) => ip === host ? { 8080: denon.target, 1255: music.target }[port] : undefined,
});
const record = (action) => room.api("denon-recording", { action });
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
    assert.ok(!capture.text.includes("private-title"));
    await record("discard");
}

async function discovery() {
    await link.stop();
    await record("start-heos");
    await seen("UNAVAILABLE");
    await link.start();
    await room.advance(9000);
    console.log("HEOS started late", event(await room.api("state"))?.state, "connections", link.connections);
    await finish();

    setup.hold = "list";
    const before = music.requests.length;
    await record("start-heos");
    await room.until(() => music.requests[before] === "player/get_players", "HEOS list request");
    await seen("UNAVAILABLE");
    console.log("An unanswered player list became unavailable.");
    await finish();

    delete setup.hold;
    setup.ip = "192.0.2.99";
    const index = music.requests.length;
    await record("start-heos");
    await seen("NO_MATCH");
    assert.deepEqual(music.requests.slice(index), ["player/get_players"]);
    console.log("No matching HEOS address. No subscription or media request.");
    await finish();
    delete setup.ip;
}

async function reports() {
    setup.hold = "state";
    const before = music.requests.length;
    await record("start-heos");
    await room.until(() => music.requests.includes("player/get_now_playing_media", before), "HEOS state query");
    await room.advance(12000);
    const missing = event(await room.api("state"));
    assert.equal(missing?.position_ms, undefined);
    console.log("HEOS list succeeded, no first state in 12 seconds", missing?.state);
    await finish();
    delete setup.hold;

    setup.state = "play";
    await record("start-heos");
    const first = await inspect(room, "playing", (v) => event(v)?.position_ms === 500);
    assert.equal(event(first).state, "PLAYING");
    const contacts = link.connections;
    await room.advance(24000);
    const quiet = await room.api("state");
    assert.ok(quiet.denonRecording.count > first.denonRecording.count);
    console.log("HEOS after 24 seconds without playing progress", event(quiet), "new connections", link.connections - contacts);
    music.interruptProgress();
    await seen("UNAVAILABLE");
    await finish();

    Object.assign(setup, { pid: 72, position: 8200, state: "pause" });
    await record("start-heos");
    const fresh = await inspect(room, "new player", (v) => event(v)?.position_ms === 8200);
    assert.equal(event(fresh).state, "PAUSED");
    console.log("A new comparison after an incomplete frame found the new player ID and position.");
    await finish();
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
    process.exit(0);
} catch (error) {
    console.error(error, room.board.serial.slice(-650));
    process.exit(1);
}

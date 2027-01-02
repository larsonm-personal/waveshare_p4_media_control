// A selected-player press belongs to the route seen at the tap. Hold
// Denon's check while the independent LG and Android TV workers advance.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { inspect, outage } from "./outage.mjs";
import { castReceiver } from "./cast.mjs";
import { receiver } from "./receiver.mjs";
import { shield } from "./shield.mjs";
import { television } from "./tv.mjs";

const [folder, image, cert, key, tvCert, tvKey] = process.argv.slice(2);
const commands = [];
const player = await shield(
    { cert: readFileSync(cert), key: readFileSync(key) },
    { onKey: (frame) => commands.push(frame.toString("hex")) },
);
const link = outage(player.remote.server);
const cast = await castReceiver({ cert: readFileSync(cert), key: readFileSync(key) });
const tv = await television({ cert: readFileSync(tvCert), key: readFileSync(tvKey) });
const denon = await receiver();
denon.state.input = "MPLAY";
const endpoints = {
    "192.0.2.10:8080": denon.target,
    "192.0.2.20:3001": tv.target,
    "192.0.2.15:6466": player.remote.target,
    "192.0.2.15:6467": player.pairing.target,
    "192.0.2.15:8009": cast.target,
};
const s = await openRoom(folder, image, { route: (ip, port) => endpoints[ip + ":" + port] });
const { api, operation, advance, until } = s;
const hdmi = "com.webos.app.hdmi1";
const other = "com.webos.app.hdmi2";

async function toggle() {
    const { dial } = await api("dial");
    return api("input", { version: dial.version, playback: "toggle" });
}
async function blocked(ack, label) {
    await advance(450);
    assert.deepEqual(commands, [], label);
    const { dial } = await api("dial");
    assert.equal(dial.feedback.id, ack.receipt);
    assert.equal(dial.feedback.state, "blocked", label);
}
async function hold() {
    // Start between full polls so the held read belongs to this press.
    const previous = denon.state.diagnostics ?? 0;
    await api("refresh", {});
    await until(() => denon.state.diagnostics > previous, "full Denon poll");
    await advance(140);
    denon.state.hold = true;
    denon.state.resume = null;
    const ack = await toggle();
    assert.equal(ack.dial.feedback.state, "pending");
    await until(() => denon.state.resume, "receiver check", 1000);
    return async (label) => {
        denon.state.hold = false;
        denon.state.resume();
        await blocked(ack, label);
    };
}

async function observeWake() {
    const keys = commands.slice();
    await api("cast", { action: "start" });
    await inspect(s, "Cast on HDMI", (v) => v.readings.cast?.active_input === true);
    const { id } = await api("route-recording", { action: "start" });
    const mark = (action) => api("route-recording", { action, id });

    // A display change can precede Android sleep. Neither implies the other.
    cast.control.activeInput = false;
    cast.control.standby = true;
    const dark = await inspect(s, "HDMI standby", (v) => v.readings.cast?.hdmi_standby === true);
    assert.equal(dark.readings.shield.on, true);
    assert.equal(dark.readings.shield.app_id, "org.app");
    await mark("dark");
    player.reportPower(false);
    const asleep = await inspect(
        s,
        "Android sleep",
        (v) => v.readings.shield?.on === false && !v.cast.active,
    );
    assert.ok(!asleep.readings.shield.app_id);
    assert.equal(asleep.readings.cast, undefined);
    assert.equal(asleep.dial.castReady, false);
    await api("cast", { action: "start" }, 409);

    // A late app during sleep must not restore playback on power alone.
    player.changeApp();
    player.reportPower(true);
    const awake = await inspect(s, "Android wake", (v) => v.readings.shield?.on === true);
    assert.ok(!awake.readings.shield.app_id);
    assert.equal(awake.dial.castReady, false);
    player.changeApp(true);
    const back = await inspect(s, "same app after wake", (v) => v.dial.castReady);
    assert.equal(back.readings.shield.app_id, "org.app");
    assert.equal(back.cast.active, false);
    assert.equal(back.readings.denon.input, "MPLAY");
    await mark("stable");

    // A fresh watch may report false for standby and omit active input.
    cast.control.activeInput = undefined;
    cast.control.standby = false;
    await api("cast", { action: "start" });
    const current = await inspect(s, "new Cast status", (v) => v.readings.cast?.hdmi_standby === false);
    assert.equal(current.readings.cast.active_input, undefined);
    const { events } = await mark("download");
    const rows = (device) => events.filter((e) => e.device === device);
    assert.deepEqual(
        rows("shield").map((e) => [e.on, e.app_id]),
        [
            [true, "org.app"],
            [false, undefined],
            [true, undefined],
            [true, "org.app"],
        ],
    );
    assert.deepEqual(
        rows("cast")
            .filter((e) => !e.issue)
            .map((e) => [e.active_input, e.hdmi_standby]),
        [
            [true, false],
            [false, true],
            [null, false],
        ],
    );
    assert.ok(rows("cast").some((e) => e.issue === "Not watching"));
    assert.deepEqual(
        rows("screen").map((e) => e.observed),
        ["dark", "stable"],
    );
    assert.deepEqual(
        rows("denon").map((e) => e.input),
        ["MPLAY"],
    );
    assert.deepEqual(commands, keys);
    assert.ok(cast.calls.every((c) => ["CONNECT", "PONG", "GET_STATUS"].includes(c)));
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(tv.log.keys, []);
    console.log(
        "Sleep cleared Cast and the app. Wake waited for a new app and explicit watch. No keys sent.",
    );
}

try {
    await until(() => s.board.ready && s.board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const form = { host: "192.0.2.15", attempt: "route" };
    await operation("shield-start", form);
    await operation("shield", { ...form, code: player.code });
    await operation("tv", { host: "192.0.2.20", attempt: "display" });
    await operation("denon", { host: "192.0.2.10", model: denon.state.model });
    const ready = await inspect(
        s,
        "routed Shield",
        (v) => v.dial.castReady && v.readings.tv?.buttons && v.readings.tv?.input_id === "HDMI_1",
    );
    if (ready.dial.page !== "home") await api("input", { version: ready.dial.version, page: "home" });

    const release = await hold();
    const finish = tv.splitSource(other);
    await advance(220);
    await release("Play/Pause escaped during a partial LG app report");
    await blocked(await toggle(), "A new tap reused the unfinished TV route");
    finish();
    await inspect(s, "new TV input", (v) => v.readings.tv?.app_id === other);
    tv.reportApp(hdmi);
    await inspect(s, "original input", (v) => v.readings.tv?.app_id === hdmi);
    assert.deepEqual(commands, []);
    console.log("A partial TV source change blocked both the held press and a new tap without replay.");

    const restored = await hold();
    tv.reportApp(other);
    tv.reportApp(hdmi);
    await advance(320);
    assert.equal((await api("state")).readings.tv.app_id, hdmi);
    await restored("Returning to the same TV input revived the previous press");
    console.log("Leaving and returning to the same input did not restore the Shield press.");

    const switched = await hold();
    denon.state.input = "SAT/CBL";
    await switched("A press followed a source change to Roku");
    await inspect(s, "Roku input", (v) => v.readings.denon?.input === "SAT/CBL");
    denon.state.input = "MPLAY";
    await api("refresh", {});
    await inspect(s, "Shield input", (v) => v.dial.castReady);
    assert.deepEqual(commands, []);
    console.log("Switching to Roku during the receiver check discarded the press even after returning.");

    const resume = await hold();
    const sessions = player.state.sessions;
    await link.stop();
    await advance(220);
    await resume("Disconnected Shield retained the press");
    player.state.keys = false;
    await link.start();
    const observer = await inspect(
        s,
        "read-only Shield route",
        (v) =>
            player.state.sessions > sessions && v.dial.castReady && v.readings.shield?.app_id === "org.app",
    );
    assert.deepEqual(observer.dial.nowPlaying.keys, []);
    assert.equal(observer.dial.navigation, "No player");
    assert.equal(observer.readings.shield.buttons, false);
    await blocked(await toggle(), "Observer offered routed playback");
    const direct = await api("input", {
        version: (await api("dial")).dial.version,
        remote: "shield",
        key: "up",
    });
    await blocked(direct, "Observer offered a direct key");
    await api("cast", { action: "start" });
    const paused = await inspect(s, "Cast without keys", (v) => v.dial.nowPlaying?.state === "Paused");
    assert.deepEqual(paused.dial.nowPlaying.keys, []);
    await link.stop();
    await inspect(s, "observer stopped", (v) => !v.cast.active && !v.dial.castReady);
    player.state.keys = true;
    await link.start();
    await inspect(s, "resumed Shield route", (v) => v.readings.shield?.buttons && v.dial.castReady);
    await api("input", { version: observer.dial.version, playback: "toggle" }, 409);
    console.log("Read-only Shield reported Cast playback without enabling keys or replaying a press.");
    assert.deepEqual(commands, []);
    const fresh = await toggle();
    await until(() => commands.length, "fresh Play/Pause");
    await advance(300);
    assert.deepEqual(commands, ["520408551003"]);
    const { dial } = await api("dial");
    assert.equal(dial.feedback.id, fresh.receipt);
    assert.equal(dial.feedback.state, "sent");
    assert.deepEqual(tv.log.keys, []);
    assert.deepEqual(denon.state.writes, []);
    console.log("Only a new Play/Pause reached the resumed Shield session.");
    for (const [playback, packet] of [
        ["play", "5204087e1003"],
        ["pause", "5204087f1003"],
        ["previous", "520408581003"],
        ["next", "520408571003"],
    ]) {
        const before = commands.length;
        const { dial } = await api("dial");
        assert.ok(dial.nowPlaying.keys.includes(playback));
        await api("input", { version: dial.version, playback });
        await until(() => commands.length > before, playback, 2000);
        await advance(180);
        assert.deepEqual(commands.slice(before), [packet]);
    }
    console.log("Play, Pause, Previous and Next each delivered one distinct Android TV short key.");
    await observeWake();

    const current = await api("state");
    assert.equal(current.readings.shield.buttons, true);
    const sent = commands.slice();
    await api("volume-limit", { previous: current.volumeLimit, db: -40 });
    s.board.turn(-1);
    await inspect(s, "receiver level", (v) => v.readings.denon?.db === -45.5);
    s.board.pointer({ x: 233, y: 55 });
    s.board.pointer(null);
    await inspect(s, "receiver mute", (v) => v.readings.denon?.muted === true);
    assert.deepEqual(denon.state.writes, [
        "/goform/formiPhoneAppVolume.xml?1+-45.5",
        "/goform/formiPhoneAppMute.xml?1+MuteOn",
    ]);
    assert.deepEqual(commands, sent);
    assert.deepEqual(tv.log.keys, []);
    console.log("Volume and mute went only to the Denon with Shield playback selected.");
    process.exit(0);
} catch (error) {
    console.error(error, s.board.serial.slice(-650));
    process.exit(1);
}

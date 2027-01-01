// Use the same six real firmware clients throughout. Only the peripherals,
// radio notifications and remote endpoints come from the test environment.
import assert from "node:assert/strict";
import { once } from "node:events";
import { connect } from "node:tls";
import { token } from "../assistant.mjs";
import { password } from "../board.mjs";
import { inspect } from "../outage.mjs";
import { phoneSetup } from "./phone.mjs";

export async function incomplete(room, host) {
    // An incomplete GET keeps the HTTPS handler busy during listener teardown.
    const socket = connect({ host: "127.0.0.1", port: room.port, rejectUnauthorized: false });
    await once(socket, "secureConnect");
    socket.on("error", () => {});
    socket.write("GET /api/state HTTP/1.1\r\nHost: 192.0.2." + host + ":18443\r\n");
    await room.advance(80);
    return socket;
}

export async function interrupt(s, { tv, ha, denon, remote, cast, music, commands, press, nextApp }) {
    const count = (name) => s.board.serial.split(name).length - 1;
    const starts = () => count("Webmin ready");
    const attempts = () => count("Trial listener attempt");
    assert.equal(starts(), 1);
    assert.equal(attempts(), 2);
    assert.ok(s.board.serial.includes("Retrying HTTPS listener"));

    const auth = { origin: "http://192.0.2.12:8123", attempt: "network" };
    await s.operation("switches", { ...auth, allow_http: true, token });
    await s.operation("assign", { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } });
    await s.operation("tv", { host: "192.0.2.20", attempt: "pair-tv" });
    await s.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });

    const healthy = (v) =>
        v.readings.denon?.db === denon.state.db &&
        v.readings.tv?.buttons &&
        v.readings.home_assistant?.sub_a?.state === ha.devices["switch.first"] &&
        v.readings.shield?.app_id === "org.app";
    const six = (v) =>
        v.denonRecording?.heos?.last?.position_ms === 500 &&
        v.readings.cast?.playback?.position_ms === 42125 &&
        v.readings.tv?.buttons &&
        v.readings.shield?.app_id &&
        v.readings.home_assistant?.sub_a?.state;
    let castBefore, musicBefore, remoteBefore, shown;
    async function start() {
        const view = await inspect(s, "route before starting observers", (v) => v.dial.castReady);
        if (!view.pairing) {
            await s.advance(1100);
            await s.api("allow-pairing", { allow: true, password });
        }
        await s.api("cast", { action: "start" });
        await s.api("denon-recording", { action: "start-heos" });
        shown = await inspect(s, "six active clients", six);
        assert.equal(shown.pairing, true);
        castBefore = cast.connections;
        musicBefore = music.connections;
        remoteBefore = remote.connections;
    }
    function retired(view) {
        assert.equal(view.denonRecording, undefined);
        assert.equal(view.pairing, false);
        assert.ok(!view.cast?.active && !view.readings.cast?.playback);
        assert.equal(cast.connections, castBefore);
        assert.equal(music.connections, musicBefore);
        assert.equal(tv.log.approvals, 1);
        assert.deepEqual(tv.log.keys, []);
        assert.deepEqual(ha.writes, []);
        assert.deepEqual(denon.state.writes, []);
        assert.deepEqual(commands, []);
    }

    async function approveWifi(ssid) {
        const previous = starts();
        const phone = phoneSetup(s);
        await phone.open();
        assert.equal((await s.http("/")).status, 200);
        const review = await s.http(
            "/api/wifi",
            { ssid, password: "phone fixture" },
            {
                "X-Puck-Request": "a".repeat(24),
            },
        );
        assert.equal(review.status, 200);
        assert.match(review.content.code, /^\d{6}$/);
        await s.advance(420);
        await phone.touch(316, 350);
        await s.until(() => starts() > previous, "locally approved Wi-Fi", 18000);
        await s.api("state", undefined, 401);
        await s.api("login", { password });
        assert.ok(JSON.stringify((await s.api("state")).dial).includes(ssid));
    }

    async function lease(host, mask = 0, failures = 0, network = 0) {
        const previous = starts();
        const tries = attempts();
        const events = count("Trial lease ");
        const reads = denon.state.reads;
        s.trial([0, host, mask, 2, failures, network]);
        await s.until(() => count("Trial lease ") > events, "change of lease", 18000);
        if (!host) {
            await s.advance(2000);
            assert.equal(attempts(), tries);
            return;
        }
        if (failures > 1) {
            // Make a real touch while the listener is still failing. A new
            // receiver poll and a painted page must both precede recovery.
            await s.until(() => attempts() === tries + failures, "last failed attempt", 12000);
            assert.ok(denon.state.reads > reads);
            assert.equal(starts(), previous);
            const stride = 466 * 2;
            const center = () => s.board.pixels.subarray(233 * stride, 234 * stride);
            const home = Buffer.from(center());
            s.board.pointer({ x: 233, y: 411 });
            s.board.pointer(null);
            await s.until(
                () => !s.board.queue.length && !s.board.touch.unread && !home.equals(center()),
                "touch before listener recovery",
                2000,
            );
            assert.equal(starts(), previous);
        }
        await s.until(() => starts() > previous, "listener rejoin", 22000);
        assert.equal(attempts(), tries + failures + 1);
        assert.equal(starts(), previous + 1);
        s.address("192.0.2." + host);
        await s.api("state", undefined, 401);
        await s.api(
            "input",
            {
                version: shown.dial.version,
                handset: "shield",
                revision: shown.dial.handsets.revision,
                x: 240,
                y: 368,
            },
            401,
        );
        await s.api("login", { password });
        if (failures > 1) {
            // At the start of the successful attempt, the physical page
            // must already be selected before any Webmin client can read it.
            const trace = [...s.board.serial.matchAll(/Trial listener attempt on (\w+)/g)];
            assert.equal(trace[tries][1], "home");
            assert.equal(trace.at(-1)[1], "scenes");
            assert.equal((await s.api("dial")).dial.page, "scenes");
            console.log("Local touch and a new receiver read worked during repeated listener failures.");
        }
    }
    async function returned(original = true) {
        const fresh = await inspect(
            s,
            "independent clients after lease",
            (v) =>
                v.readings.denon?.db === denon.state.db &&
                v.readings.tv?.buttons &&
                v.readings.home_assistant?.sub_a?.state === ha.devices["switch.first"] &&
                v.readings.shield?.app_id === (original ? "org.app" : "org.new"),
            30000,
        );
        assert.ok(remote.connections > remoteBefore);
        retired(fresh);
        await s.advance(3500);
        retired(await s.api("state"));
    }

    await inspect(s, "first paired readings", healthy);
    await start();
    s.trial([0, 2, 0, 1, 0, 0]);
    await s.until(() => count("Trial lease ") === 1, "bars only");
    const signal = await s.api("state");
    assert.ok(six(signal) && signal.pairing);
    assert.equal(starts(), 1);
    assert.equal(attempts(), 2);
    console.log(
        "First bind failure recovered. Signal alone preserved the session, setup and both observers.",
    );

    await s.api("input", { version: signal.dial.version, page: "home" });
    let host = 2;
    for (const next of [2, 3]) {
        ha.control.holdRead = "switch.first";
        await s.api("refresh", {});
        await s.until(() => ha.control.resume, "pending switch");
        const pending = await incomplete(s, host);
        const resumes = tv.log.resumptions;
        await lease(0);
        ha.control.resume();
        delete ha.control.resume;
        denon.state.db -= 1;
        ha.devices["switch.first"] = next === 2 ? "on" : "off";
        nextApp(next === 3);
        await lease(next, 0, next === 2 ? 5 : 1);
        await returned(next === 3);
        assert.ok(tv.log.resumptions > resumes);
        assert.ok(pending.destroyed);
        host = next;
        await start();
    }
    console.log(
        "Two lease losses retired incomplete GETs, held reads, cookies, controls and optional observers.",
    );

    denon.state.db -= 1;
    await lease(4);
    await returned();
    await start();
    await lease(4, 248);
    const excluded = await s.api("state");
    for (const id of ["tv", "denon", "home_assistant", "shield"])
        assert.equal(excluded.connected[id], false, id);
    retired(excluded);
    assert.equal(remote.connections, remoteBefore);

    const before = ha.control.attempts;
    await approveWifi("Second fixture");
    await lease(4, 0, 0, 1);
    await inspect(s, "network-specific credential block", (v) =>
        /HTTP access blocked/.test(v.readings.home_assistant?.error),
    );
    await s.advance(8500);
    assert.equal(ha.control.attempts, before);
    retired(await s.api("state"));
    await approveWifi("Puck fixture");
    await returned();
    await start();
    await press();
    assert.equal(commands.length, 1);
    assert.deepEqual(ha.writes, []);
    assert.deepEqual(denon.state.writes, []);
    assert.deepEqual(tv.log.keys, []);
    console.log("Address, mask and SSID changes passed. All six returned. One fresh Shield Up arrived once.");
}

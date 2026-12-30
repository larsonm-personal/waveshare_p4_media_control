import assert from "node:assert/strict";
import { createHash, X509Certificate } from "node:crypto";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:tls";
import { password, openRoom } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { player } from "./heos.mjs";
import { television } from "./tv.mjs";
import { checkpoint, exercise } from "../migration/combined.mjs";
import { begin } from "../migration/device.mjs";
import { castReceiver } from "./cast.mjs";
import { assistant, token } from "./assistant.mjs";
import { inspect, outage } from "./outage.mjs";

const [folder, image, certFile, keyFile] = process.argv.slice(2);
const cert = readFileSync(certFile),
    key = readFileSync(keyFile);
const host = "192.0.2.15";
const commands = [];
let passcode,
    approved,
    pings = 0,
    s;

function publicNumbers(raw) {
    const rsa = new X509Certificate(raw).publicKey.export({ format: "jwk" });
    return Buffer.concat([Buffer.from(rsa.n, "base64url"), Buffer.from(rsa.e, "base64url")]);
}
const hex = (text) => Buffer.from(text, "hex");
async function server(connected) {
    const server = createServer({ cert, key, requestCert: true, rejectUnauthorized: false }, (socket) => {
        socket.on("error", () => {});
        // All fixture messages are deliberately below 128 bytes.
        const write = (bytes) => socket.write(Buffer.concat([Buffer.of(bytes.length), bytes]));
        const handle = connected(socket.getPeerCertificate(), write);
        let queued = Buffer.alloc(0);
        socket.on("data", (data) => {
            queued = Buffer.concat([queued, data]);
            while (queued.length > 0 && queued.length > queued[0]) {
                const len = queued[0] + 1;
                handle(queued.subarray(1, len));
                queued = queued.subarray(len);
            }
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { server, target: { host: "127.0.0.1", port: server.address().port } };
}
const pairing = await server((peer, write) => {
    let step = 0;
    const nonce = Buffer.of(0x13, 0xe3);
    const proof = createHash("sha256")
        .update(publicNumbers(peer.raw))
        .update(publicNumbers(cert))
        .update(nonce)
        .digest();
    return (frame) => {
        assert.equal(frame.subarray(0, 5).toString("hex"), "080210c801");
        const ok = (field) => write(hex("080210c801" + field));
        switch (step++) {
            case 0:
                assert.ok(frame.includes("Media Puck"));
                ok("5a00");
                break;
            case 1:
                assert.equal(frame.subarray(5).toString("hex"), "a201080a04080310061801");
                ok("a20106120408031006");
                break;
            case 2:
                assert.equal(frame.subarray(5).toString("hex"), "f201080a04080310061001");
                passcode = Buffer.concat([proof.subarray(0, 1), nonce]).toString("hex");
                ok("fa0100");
                break;
            case 3:
                assert.deepEqual(frame.subarray(-32), proof);
                approved = peer.fingerprint256;
                ok("ca0200");
                break;
            default:
                assert.fail("Repeated pairing");
        }
    };
});
let changeApp, trial;
let original = true;
const remote = await server((peer, write) => {
    changeApp = (original = false) =>
        write(hex(original ? "a2010b0a0962076f72672e617070" : "a2010b0a0962076f72672e6e6577"));
    assert.ok(approved && approved === peer.fingerprint256);
    write(hex("0a0c082712080a06536869656c64"));
    return (frame) => {
        if (frame[0] === 10) write(hex("12020827"));
        else if (frame[0] === 18) {
            write(hex("c202020801"));
            changeApp(original);
            write(hex("42020823"));
        } else if (frame[0] === 74) {
            assert.equal(frame.toString("hex"), "4a020823");
            pings++;
        } else {
            trial?.seen("key");
            commands.push(frame.toString("hex"));
        }
    };
});
const combined = process.argv.indexOf("--combined");
const tv =
    combined < 0
        ? undefined
        : await television({
              cert: readFileSync(process.argv[combined + 1]),
              key: readFileSync(process.argv[combined + 2]),
          });
const ha = await assistant();
const denon = await receiver();
denon.state.input = "MPLAY";
const cast = await castReceiver({ cert, key });
const leases = process.argv.includes("--leases");
const heos = leases ? await player("192.0.2.10") : undefined;
const interruptions =
    leases || process.argv.includes("--outages")
        ? { remote: outage(remote.server), cast: outage(cast.server) }
        : undefined;
const route = (ip, port) => {
    if (heos && ip === "192.0.2.10" && port === 1255) return heos.target;
    return tv && ip === "192.0.2.20" && port === 3001
        ? tv.target
        : ip === "192.0.2.12" && port === 8123
          ? ha.target
          : ip === "192.0.2.10" && port === 8080
            ? denon.target
            : ip === host && { 6466: remote.target, 6467: pairing.target, 8009: cast.target }[port];
};
async function boot(saved) {
    s = await openRoom(folder, image, { route, saved });
    await s.until(() => s.board.ready && s.board.serial.includes("Webmin ready"), "startup");
    await s.api("login", { password });
}
async function press(label = "shield-up") {
    await s.until(() => pings > (commands.length ? 1 : 0), "Shield heartbeat", 12000);
    // The task replies to a heartbeat before the dial collects its new observation.
    let view;
    for (let i = 0; i < 12; ++i) {
        view = await s.api("state");
        if (view.readings.shield?.app_id) break;
        await s.advance(75);
    }
    assert.equal(view.readings.shield.app_id, "org.app");
    assert.equal(view.readings.shield.on, true);
    const count = commands.length;
    // Combined runs compare the same packet capture with the reference
    // image, which predates the individual controller dispatch markers.
    trial = tv ? undefined : await begin(s, label, 6466);
    await s.api("input", {
        version: view.dial.version,
        handset: "shield",
        revision: view.dial.handsets.revision,
        x: 240,
        y: 368,
    });
    await s.until(() => commands.length > count, "Shield Up");
    assert.equal(commands.at(-1), "520408131003");
    if (trial || tv) await s.advance(130);
    assert.equal(commands.length, count + 1);
    await trial?.finish(commands.length - count);
    trial = undefined;
}
async function recover(links) {
    const count = commands.length;
    await links.cast.stop();
    const stopped = await inspect(s, "Cast to stop", (v) => !v.cast.active);
    assert.equal(stopped.readings.cast, undefined);
    assert.ok(stopped.cast.message);
    await links.cast.start();
    const sessions = links.cast.connections;
    await s.advance(5000);
    assert.equal((await s.api("state")).cast.active, false);
    assert.equal(links.cast.connections, sessions);
    await s.api("cast", { action: "start" });
    await inspect(s, "Cast reading", (v) => v.readings.cast?.playback);
    assert.ok(links.cast.connections > sessions);
    console.log("Cast stopped on disconnect. An explicit Start received new playback.");

    cast.control.silent = true;
    await s.until(() => cast.control.withheld > 0, "unanswered Cast request", 5500);
    const quiet = await inspect(s, "Cast status timeout", (v) => !v.cast.active);
    assert.equal(quiet.readings.cast, undefined);
    cast.control.silent = false;
    await s.api("cast", { action: "start" });
    await inspect(s, "Cast after timeout", (v) => v.readings.cast?.playback);
    assert.equal(commands.length, count);
    console.log("Cast retired a silent status request. Start restored playback without sending a key.");

    await links.remote.stop();
    await s.advance(5500);
    const off = await s.api("state");
    assert.ok(!off.readings.shield?.app_id);
    assert.equal(off.cast.active, false);
    const before = pings;
    await links.remote.start();
    await s.until(() => pings > before, "resumed paired session", 16000);
    await inspect(s, "current Shield", (v) => v.readings.shield?.app_id === "org.app" && v.dial.castReady);
    assert.equal(commands.length, count);
    await press();
    assert.equal(commands.length, count + 1);
    console.log("Shield recovered with the paired identity. Only a fresh press sent a key.");

    // The fixture sends one greeting and heartbeat, then deliberately
    // leaves the socket open. A dead peer need not produce a TCP close.
    const fresh = pings;
    await s.until(() => pings > fresh, "reconnect after silent Shield", 43000);
    assert.equal(commands.length, count + 1);
    console.log("Shield also reconnected after a silent open stream, with no duplicate key.");

    const replacement = process.argv.indexOf("--replacement");
    if (replacement >= 0) await changedCertificate(links.remote, replacement);
}

async function changedCertificate(link, index) {
    await link.stop();
    await inspect(s, "Shield no longer current", (v) => !v.readings.shield?.app_id);
    const before = pings;
    const keys = commands.length;
    remote.server.setSecureContext({
        cert: readFileSync(process.argv[index + 1]),
        key: readFileSync(process.argv[index + 2]),
    });
    let rejected = false;
    remote.server.once("tlsClientError", () => {
        rejected = true;
    });
    const contacts = link.connections;
    await link.start();
    await s.until(() => link.connections > contacts, "replacement Shield", 11000);
    await s.until(() => rejected, "TLS refusal at the replacement Shield", 5000);
    assert.equal(pings, before);
    assert.equal(commands.length, keys);
    remote.server.setSecureContext({ cert, key });
    await s.until(() => pings > before, "original Shield in the same boot", 20000);
    await inspect(s, "original Shield app", (v) => v.readings.shield?.app_id === "org.app");
    assert.equal(commands.length, keys);
    console.log(
        "Changed Shield certificate rejected. Original Shield recovered in the same boot. No extra keys.",
    );
}

try {
    await boot();
    if (tv && !leases) await checkpoint(s, "ready", { at: s.chip.emulated_us() });
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    const form = { host, attempt: "test-prompt" };
    const before = s.chip.emulated_us();
    await s.operation("shield-start", form);
    assert.ok(passcode);
    console.log(
        "Shield pairing ready after",
        Math.floor((s.chip.emulated_us() - before) / 1000),
        "ms on the P4",
    );
    if (process.argv.includes("--expiry")) {
        await s.advance(91000);
        await s.operation("shield", { ...form, code: passcode }, 400);
        assert.equal(approved, undefined);
        await s.operation("shield-start", form);
        console.log("Expired Shield prompt denied. A fresh prompt was available.");
    }
    await s.operation("shield", { ...form, attempt: "stale", code: passcode }, 400);
    assert.equal(approved, undefined);
    await s.operation("shield", { ...form, code: passcode });
    if (leases) {
        const { interrupt } = await import("./trial/leases.mjs");
        await interrupt(s, {
            tv,
            ha,
            denon,
            commands,
            press,
            remote: interruptions.remote,
            cast: interruptions.cast,
            music: outage(heos.server),
            nextApp(same) {
                original = same;
            },
        });
        process.exit(0);
    }
    if (tv) {
        await exercise(s, tv, ha, denon, press, commands);
        process.exit(0);
    }
    const auth = { origin: "http://192.0.2.12:8123", attempt: "independent" };
    await s.operation("switches", { ...auth, allow_http: true, token });
    await s.operation("assign", { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } });
    ha.control.holdRead = "switch.first";
    await s.api("refresh", {});
    await s.until(() => ha.control.resume, "held HA poll");
    await press();
    ha.control.resume();
    assert.deepEqual(ha.writes, []);
    console.log("Named Shield Up worked with a pending HA read.");
    await s.api("cast", { action: "start" }, 409);
    await s.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const waitFor = async (test) => {
        for (let i = 0; i < 22; ++i) {
            const state = await s.api("state");
            if (test(state)) return state;
            await s.advance(200);
        }
        throw Error("Missing Cast observation. Requests: " + cast.calls.join(", "));
    };
    await waitFor((v) => v.dial.castReady);
    assert.deepEqual(cast.calls, []);
    await s.api("cast", { action: "start" });
    const view = await waitFor((v) => v.readings.cast?.playback);
    assert.deepEqual(view.readings.cast.playback, {
        state: "PAUSED",
        position_ms: 42125,
        duration_ms: 125000,
        codecs: "avc1, mp4a",
    });
    assert.ok(!JSON.stringify(view).includes("not-for-display"));
    assert.ok(cast.calls.includes("PONG"));
    if (interruptions) {
        await recover(interruptions);
        process.exit(0);
    }
    await s.api("input", { version: view.dial.version, page: "home" });
    // A wheel swipe on Home crosses Play/Pause. Only a tap should send it.
    s.board.pointer({ x: 233, y: 253 });
    s.board.pointer({ x: 233, y: 213 });
    s.board.pointer(null);
    await s.advance(700);
    assert.equal(commands.length, 1, "Wheel motion pressed Play");
    // An approval from the paired player is independent of a routed
    // play/pause. Change the active app while Denon's response is pending.
    async function holdTap(browser = false) {
        // Begin between full diagnostic polls. A blocked background poll
        // would not prove the keypad preflight was already in flight.
        const previous = denon.state.diagnostics ?? 0;
        await s.api("refresh", {});
        await s.until(() => denon.state.diagnostics > previous, "fresh full poll before guarded key");
        await s.advance(140);
        denon.state.hold = true;
        denon.state.resume = null;
        let form;
        if (browser) {
            const { dial } = await s.api("state");
            form = { version: dial.version, gesture: "touch 233 233 233 233" };
            await s.api("input", form);
        } else {
            s.board.pointer({ x: 233, y: 233 });
            s.board.pointer(null);
        }
        await s.until(() => denon.state.resume, "guarded keypad input");
        return form;
    }
    function release() {
        denon.state.hold = false;
        denon.state.resume();
    }
    // No HEOS peer exists on this receiver. Keep recording across the
    // app change without granting a key to either optional observer.
    const record = (action) => s.api("denon-recording", { action });
    await record("start-heos");
    await holdTap();
    changeApp();
    const stopped = await waitFor((v) => !v.cast.active && v.readings.shield.app_id === "org.new");
    release();
    assert.ok(!stopped.readings.cast);
    assert.deepEqual(denon.state.writes, []);
    assert.equal(stopped.readings.shield.app_id, "org.new");
    await s.advance(300);
    assert.equal(commands.length, 1, "Replaced app received the held key");
    const recorded = await record("finish");
    assert.equal(recorded.phase, "ready");
    assert.ok(recorded.count > 0);
    assert.ok((await record("download")).text.length);
    await record("discard");
    console.log(
        "Read-only Cast timeline and heartbeat passed. An app change stopped Cast while receiver recording survived missing HEOS.",
    );
    // Wait for both subscription events before releasing the read. The app name alone
    // is identical to the displayed name when the network read finishes.
    await holdTap();
    changeApp(true);
    changeApp();
    const back = await waitFor(
        (v) =>
            v.readings.shield.revision !== stopped.readings.shield.revision &&
            v.readings.shield.app_id === "org.new",
    );
    assert.ok(back.readings.shield.revision >= stopped.readings.shield.revision + 2);
    release();
    await s.advance(400);
    assert.equal(commands.length, 1, "A-B-A revived a pending press");
    await holdTap();
    await s.advance(2150);
    release();
    await s.advance(500);
    assert.equal(commands.length, 1, "An expired preflight gained a new deadline");
    const old = await holdTap(true);
    await s.api("input", old, 409);
    // A complete local swipe takes control without dispatching a player action.
    s.board.pointer({ x: 233, y: 253 });
    s.board.pointer({ x: 233, y: 213 });
    s.board.pointer(null);
    await s.advance(180);
    release();
    await s.advance(400);
    assert.equal(commands.length, 1, "A withdrawn browser key survived local takeover");
    await holdTap(true);
    await s.api("logout", {});
    release();
    await s.advance(400);
    assert.equal(commands.length, 1, "A logged-out user retained the pending key");
    await s.api("login", { password });
    console.log("A duplicate input, local takeover and logout left the Shield untouched.");
    await holdTap();
    denon.state.input = "BD";
    release();
    await waitFor((v) => v.readings.denon.input === "BD");
    assert.equal(commands.length, 1);
    denon.state.input = "MPLAY";
    await s.api("refresh", {});
    await waitFor((v) => v.dial.castReady);
    trial = await begin(s, "shield-routed", 6466);
    s.board.pointer({ x: 233, y: 233 });
    s.board.pointer(null);
    await s.until(() => commands.length === 2, "press after reconnect");
    assert.equal(commands.at(-1), "520408551003");
    await trial?.finish(commands.length - 1);
    trial = undefined;
    console.log(
        "App and receiver input changes blocked old presses. A fresh tap sent one Play/Pause to the fixture.",
    );
    const flash = s.flash;
    await s.stop();
    await boot(flash);
    await press();
    assert.equal(commands.length, 3);
    if (process.argv.includes("--timing")) {
        for (let i = 0; i < 8; ++i) await press("shield-warm");
        assert.equal(commands.length, 11);
    }
    console.log("Android TV pairing, approval, app, heartbeat, first tap and reconnect passed.");
    process.exit(0);
} catch (error) {
    console.error(error, s?.board.serial.slice(-1200));
    process.exit(1);
}

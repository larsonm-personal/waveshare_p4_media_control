import assert from "node:assert/strict";
import { createHash, X509Certificate } from "node:crypto";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:tls";
import { password, openRoom } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { castReceiver } from "./cast.mjs";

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
    return { host: "127.0.0.1", port: server.address().port };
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
let changeApp;
const remote = await server((peer, write) => {
    changeApp = () => write(hex("a2010b0a0962076f72672e6e6577"));
    assert.ok(approved && approved === peer.fingerprint256);
    write(hex("0a0c082712080a06536869656c64"));
    return (frame) => {
        if (frame[0] === 10) write(hex("12020827"));
        else if (frame[0] === 18) {
            write(hex("c202020801"));
            write(hex("a2010b0a0962076f72672e617070"));
            write(hex("42020823"));
        } else if (frame[0] === 74) {
            assert.equal(frame.toString("hex"), "4a020823");
            pings++;
        } else commands.push(frame.toString("hex"));
    };
});
const denon = await receiver();
denon.state.input = "MPLAY";
const cast = await castReceiver({ cert, key });
const route = (ip, port) =>
    ip === "192.0.2.10" && port === 8080
        ? denon.target
        : ip === host && { 6466: remote, 6467: pairing, 8009: cast.target }[port];
async function boot(saved) {
    s = await openRoom(folder, image, { route, saved });
    await s.until(() => s.board.ready && s.board.serial.includes("Webmin ready"), "startup");
    await s.api("login", { password });
}
async function press() {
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
    await s.api("input", {
        version: view.dial.version,
        handset: "shield",
        revision: view.dial.handsets.revision,
        x: 240,
        y: 368,
    });
    await s.until(() => commands.length > count, "Shield Up");
    assert.equal(commands.at(-1), "520408131003");
}
try {
    await boot();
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
    await s.operation("shield", { ...form, attempt: "stale", code: passcode }, 400);
    assert.equal(approved, undefined);
    await s.operation("shield", { ...form, code: passcode });
    await press();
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
    await s.api("input", { version: view.dial.version, page: "home" });
    // A wheel swipe on Home crosses Play/Pause. Only a tap should send it.
    s.board.pointer({ x: 233, y: 253 });
    s.board.pointer({ x: 233, y: 213 });
    s.board.pointer(null);
    await s.advance(700);
    assert.equal(commands.length, 1);
    // An approval from the paired player is independent of a routed
    // play/pause. Change the active app while Denon's response is pending.
    async function holdTap() {
        denon.state.hold = true;
        denon.state.resume = null;
        s.board.pointer({ x: 233, y: 233 });
        s.board.pointer(null);
        await s.until(() => denon.state.resume, "guarded keypad input");
    }
    function release() {
        denon.state.hold = false;
        denon.state.resume();
    }
    await holdTap();
    changeApp();
    await s.advance(210);
    release();
    const stopped = await waitFor((v) => !v.cast.active);
    assert.ok(!stopped.readings.cast);
    assert.deepEqual(denon.state.writes, []);
    assert.equal(stopped.readings.shield.app_id, "org.new");
    await s.advance(300);
    assert.equal(commands.length, 1);
    console.log("Read-only Cast timeline and heartbeat passed. An app change stopped monitoring.");
    await holdTap();
    denon.state.input = "BD";
    release();
    await waitFor((v) => v.readings.denon.input === "BD");
    assert.equal(commands.length, 1);
    denon.state.input = "MPLAY";
    await s.api("refresh", {});
    await waitFor((v) => v.dial.castReady);
    s.board.pointer({ x: 233, y: 233 });
    s.board.pointer(null);
    await s.until(() => commands.length === 2, "press after reconnect");
    assert.equal(commands.at(-1), "520408551003");
    console.log(
        "App and receiver input changes blocked old presses. A fresh tap sent one Play/Pause to the fixture.",
    );
    const flash = s.flash;
    await s.stop();
    await boot(flash);
    await press();
    assert.equal(commands.length, 3);
    console.log("Android TV pairing, approval, app, heartbeat, first tap and reconnect passed.");
    process.exit(0);
} catch (error) {
    console.error(error.message, s?.board.serial.slice(-1200));
    process.exit(1);
}

// Use real loopback sockets, advancing only the guest time supplied to peers.
import assert from "node:assert/strict";
import { connect } from "node:tls";
import { request } from "node:http";
import { once } from "node:events";
import { setImmediate as yieldIO } from "node:timers/promises";
import { equipment } from "../../desktop/firmware/host/equipment.mjs";
import { isolated } from "../../desktop/firmware/host/isolated.mjs";
import { rehearsal } from "../../desktop/firmware/host/rehearsal.mjs";

const slices = [];
const timeline = rehearsal((event) => slices.push(event));
let drops = 0;
const d = await equipment(timeline, () => drops++);
const net = isolated(structuredClone(d.peers), d.wifi);
const avr = "192.0.2.10";
const state = d.snapshot;
const fault = (...args) => assert.ok(d.fault(...args));
async function until(check) {
    const limit = performance.now() + 3000;
    while (!check()) {
        assert.ok(performance.now() < limit, "No loopback progress");
        await yieldIO();
    }
}
async function send(host, port, path, body, headers) {
    const req = request({
        ...net.route(host, port),
        path,
        agent: false,
        headers,
        method: body ? "POST" : "GET",
        signal: AbortSignal.timeout(4000),
    });
    const result = once(req, "response").catch((err) => err);
    req.end(body);
    const reply = await result;
    if (!Array.isArray(reply)) return reply.code;
    let text = "";
    for await (const part of reply[0]) text += part;
    return text;
}
async function identity(host, port) {
    const socket = connect({ ...net.route(host, port), rejectUnauthorized: false });
    try {
        await once(socket, "secureConnect", { signal: AbortSignal.timeout(3000) });
        return socket.getPeerCertificate().fingerprint256;
    } finally {
        socket.destroy();
    }
}
const fingerprints = () =>
    Promise.all([
        identity("192.0.2.20", 3001),
        identity("192.0.2.15", 6466),
        identity("192.0.2.15", 6467),
        identity("192.0.2.15", 8009),
    ]);
async function discover() {
    const answers = [];
    await net.datagram(
        {
            host: "239.255.255.250",
            port: 1900,
            data: Buffer.from("M-SEARCH * HTTP/1.1\r\nST: urn:schemas-denon-com:device:AiosDevice:1\r\n\r\n"),
        },
        (ip) => answers.push(ip),
    );
    return answers;
}
const identify = () => send(avr, 8080, "/goform/Deviceinfo.xml");
try {
    const { token } = d.setup("token");
    assert.equal(state().timeline.initial.denon.db, -45);
    assert.equal(d.clock("step"), false);
    timeline.elapsed(0);
    assert.equal(slices.pop().fast, false);
    d.clock("pause");
    timeline.elapsed(25);
    assert.ok(state().timeline.paused);
    fault("denon", "slow");
    const reply = identify();
    await until(() => state().timeline.next);
    const due = state().timeline.next.at;
    assert.ok(due >= 525 && due <= 625);
    assert.ok(d.clock("step"));
    while (!state().timeline.paused) {
        const { ms, fast } = slices.pop();
        assert.ok(fast && ms <= 25);
        timeline.elapsed(ms);
    }
    assert.equal(timeline.now(), due);
    assert.match(await reply, /AVR-X3900H/);
    fault("denon", "silent");
    const silent = identify();
    await until(() => state().events.length === 2);
    timeline.elapsed(2000);
    assert.equal(state().timeline.next, null);
    fault("denon", "disconnect");
    assert.equal(await silent, "ECONNRESET");
    fault("denon", "normal");
    assert.deepEqual(await discover(), [avr]);
    fault("network", "leave");
    assert.deepEqual(await discover(), []);
    assert.equal(drops, 1);
    assert.equal(net.route(avr, 8080), null);
    assert.ok(state().online.denon);
    fault("network", "join");
    fault("heos", "move");
    assert.deepEqual(await discover(), ["192.0.2.110"]);
    assert.ok(net.route("192.0.2.110", 1255) && net.route("192.0.2.110", 8080));
    assert.equal(net.route(avr, 8080), null);
    fault("denon", "move");
    assert.ok(net.route(avr, 8080));
    fault("assistant", "lose");
    const write = () =>
        send(
            "192.0.2.12",
            8123,
            "/api/services/switch/turn_on",
            JSON.stringify({ entity_id: "switch.rack_a" }),
            { Authorization: "Bearer " + token },
        );
    assert.equal(await write(), "ECONNRESET");
    assert.equal(state().assistant["switch.rack_a"], "on");
    assert.equal(await write(), "[]");
    assert.deepEqual(
        state().commands.map((c) => c.lost),
        [true, false],
    );
    const before = await fingerprints();
    for (const name of Object.keys(state().online)) {
        fault(name, "replace");
        assert.equal(state().online[name], false);
        timeline.elapsed(1999);
        assert.equal(state().online[name], false);
        timeline.elapsed(1);
        assert.equal(state().online[name], true);
    }
    const after = await fingerprints();
    assert.equal(after[1], after[2]);
    assert.equal(new Set([...before, ...after]).size, 6);
    assert.notEqual(d.setup("token").token, token);
    assert.match(await identify(), /AVR-X4001H/);
    assert.ok(!JSON.stringify(state()).includes(token));
    for (let i = 0; i < 16; i++) fault("tv", i % 2 ? "normal" : "offline", 500);
    assert.equal(d.fault("tv", "normal", 500), false);
    timeline.elapsed(500);
    assert.ok(state().online.tv);
    assert.equal(state().timeline.next, null);
    assert.equal(d.fault("tv", "constructor"), false);
    assert.equal(d.fault("tv", "offline", -1), false);
    for (let i = 0; i < 150; i++) d.press("denon", "mute");
    assert.ok(state().timeline.omitted && state().timeline.history.length === 128);
    console.log(
        "Guest-paced replies, disconnect, Wi-Fi, leases, reply loss, replacement and bounded ordering passed.",
    );
} finally {
    timeline.close();
    await d.close();
}

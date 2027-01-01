// Simulate losing a peer after the headers and some of a declared body.
// The prefix could be acted upon if a handler mistook it for a whole request.
import assert from "node:assert/strict";
import { once } from "node:events";
import { Agent, request } from "node:http";
import { assistant, token } from "./assistant.mjs";
import { receiverCut } from "./receiver_cut.mjs";
import { receiver } from "./receiver.mjs";
import { readBody } from "./body.mjs";
import { outage } from "./outage.mjs";

async function interrupt(peer, path, prefix, headers = {}) {
    const link = outage(peer.server);
    const options = { ...peer.target, method: "POST", path, agent: false };
    const body = prefix + " ";
    const start = () =>
        request({
            ...options,
            headers: { ...headers, "Content-Length": Buffer.byteLength(body) },
        });
    try {
        const seen = once(peer.server, "request", { signal: AbortSignal.timeout(5000) });
        const partial = start();
        const reset = once(partial, "error");
        partial.write(prefix);
        const [incoming] = await Promise.race([
            seen,
            reset.then(([error]) => {
                throw error;
            }),
        ]);
        assert.equal(incoming.complete, false);
        await link.stop();
        const [error] = await reset;
        assert.equal(error.code, "ECONNRESET");
        assert.equal(incoming.destroyed, true);
        // The complete control below is a separate request.
        assert.deepEqual(peer.writes ?? peer.state.writes, []);
        assert.equal((peer.control ?? peer.state).incompleteBodies, 1);
        await link.start();
        const whole = start();
        const response = once(whole, "response");
        whole.end(body);
        const [reply] = await response;
        assert.equal(reply.statusCode, 200);
        reply.resume();
        await once(reply, "end");
    } finally {
        if (peer.server.listening) await link.stop();
    }
}

async function checkReceiver() {
    const peer = await receiver();
    await interrupt(peer, "/goform/AppCommand.xml", "<cmd>GetAllZonePowerStatus</cmd>");
    assert.equal(peer.state.incompleteBodies, 1);
    assert.equal(peer.state.reads, 1);
    assert.deepEqual(peer.state.writes, []);
}
async function checkAssistant() {
    const peer = await assistant();
    const body = { entity_id: "switch.first" };
    await interrupt(peer, "/api/services/switch/turn_on", JSON.stringify(body), {
        Authorization: "Bearer " + token,
    });
    assert.equal(peer.control.attempts, 2);
    assert.equal(peer.control.incompleteBodies, 1);
    assert.deepEqual(
        peer.writes.map((item) => item.data),
        [body],
    );
    assert.equal(peer.devices["switch.first"], "on");
}

// Reverse the guest cut. The body is already on the wire to the relay.
// Only releasing it before the outage may let the receiver act.
async function receiverOrder(releaseFirst) {
    const peer = await receiver();
    const link = outage(peer.server);
    const relay = await receiverCut(peer);
    const agent = new Agent({ keepAlive: true, maxSockets: 1 });
    try {
        const body = "<cmd>GetAllZonePowerStatus</cmd>";
        const signal = AbortSignal.timeout(5000);
        // Arm between requests on the same connection, as on the puck.
        const first = request({ ...relay.target, path: "/goform/Deviceinfo.xml", agent, signal });
        const ready = once(first, "response");
        first.end();
        const [info] = await ready;
        info.resume();
        await once(info, "end");
        const seen = once(peer.server, "request", { signal });
        relay.arm();
        const poll = request({
            ...relay.target,
            path: "/goform/AppCommand.xml",
            method: "POST",
            agent,
            signal,
            headers: { "Content-Length": Buffer.byteLength(body) },
        });
        const result = once(poll, "response").catch((error) => error);
        poll.end(body);
        const [incoming] = await seen;
        assert.equal(link.connections, 1);
        assert.equal(relay.incoming, incoming);
        assert.ok(!incoming.complete);
        assert.equal(peer.state.reads, 0);
        if (releaseFirst) {
            relay.release();
            const [reply] = await result;
            assert.equal(reply.statusCode, 200);
            reply.resume();
            await once(reply, "end");
        }
        await link.stop();
        if (!releaseFirst) assert.equal((await result).code, "ECONNRESET");
        assert.equal(peer.state.reads, Number(releaseFirst));
        assert.equal(peer.state.incompleteBodies, Number(!releaseFirst));
        assert.deepEqual(peer.state.writes, []);
    } finally {
        agent.destroy();
        relay.close();
        if (peer.server.listening) await link.stop();
    }
}

// One accepted command. A dropped reply leaves the sender uncertain.
// Only a separate observation can confirm the actual switch state.
async function switchOrder(drop) {
    const peer = await assistant();
    const link = outage(peer.server);
    const id = "switch.first";
    const headers = { Authorization: "Bearer " + token };
    const signal = AbortSignal.timeout(5000);
    const events = [];
    const held = Promise.withResolvers();
    peer.control.hold = true;
    peer.control.trace = (event) => {
        events.push(event);
        if (event === "held") held.resolve();
    };
    try {
        const write = request({
            ...peer.target,
            headers,
            method: "POST",
            path: "/api/services/switch/turn_on",
            agent: false,
            signal,
        });
        const result = once(write, "response").catch((error) => error);
        write.end(JSON.stringify({ entity_id: id }));
        await Promise.race([
            held.promise,
            result.then(() => {
                throw Error("switch never held");
            }),
        ]);
        assert.equal(peer.writes.length, 1);
        assert.equal(peer.devices[id], "off");
        if (drop) peer.control.loseReply = id;
        peer.control.release();
        delete peer.control.release;
        const answer = await result;
        if (drop) assert.equal(answer.code, "ECONNRESET");
        else {
            assert.equal(answer[0].statusCode, 200);
            answer[0].resume();
            await once(answer[0], "end");
        }
        assert.deepEqual(events, ["headers", "body", "held", drop ? "drop" : "ack"]);
        const read = request({ ...peer.target, headers, path: "/api/states/" + id, agent: false, signal });
        const response = once(read, "response");
        read.end();
        const [reply] = await response;
        assert.equal(reply.statusCode, 200);
        let json = "";
        for await (const chunk of reply) json += chunk;
        assert.equal(JSON.parse(json).state, "on");
        assert.deepEqual(peer.traffic, ["write " + id, "read " + id]);
        assert.equal(peer.writes.length, 1);
    } finally {
        peer.control.release?.();
        await link.stop();
    }
}

// A different error or a reset after the body arrived must still surface.
for (const [code, complete, destroyed] of [
    ["ECONNRESET", true, true],
    ["ECONNRESET", false, false],
    ["EIO", false, true],
]) {
    const error = Object.assign(new Error("Unexpected stream failure"), { code });
    const stream = {
        complete,
        destroyed,
        async *[Symbol.asyncIterator]() {
            yield Buffer.from("prefix");
            throw error;
        },
    };
    await assert.rejects(readBody(stream), (reason) => reason === error);
}

await checkReceiver();
await checkAssistant();
for (const first of [false, true]) {
    await receiverOrder(first);
    await switchOrder(first);
}
console.log(
    "Incomplete requests discarded. Receiver reads 0/1. Switch acknowledged or lost reply: one write, one readback, confirmed on.",
);

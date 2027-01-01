// Hold one real receiver poll after forwarding its headers. The P4 reuses
// connections. Track Content-Length even before arming so a body fragment
// can never be mistaken for a new request.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createConnection, createServer } from "node:net";

export async function receiverCut(peer) {
    const host = "127.0.0.1";
    assert.equal(peer.target.host, host);
    let armed = false;
    let held;
    const relay = createServer((client) => {
        const upstream = createConnection(peer.target);
        function stop(error) {
            client.destroy();
            upstream.destroy();
            if (error && !["ECONNRESET", "ECONNREFUSED", "EPIPE"].includes(error.code)) throw error;
        }
        for (const stream of [client, upstream]) {
            stream.once("error", stop);
            stream.once("close", () => stop());
        }
        upstream.pipe(client);
        let pending = Buffer.alloc(0);
        let remaining = 0;
        function inspect(bytes) {
            pending = Buffer.concat([pending, bytes]);
            while (pending.length) {
                if (remaining) {
                    const n = Math.min(remaining, pending.length);
                    upstream.write(pending.subarray(0, n));
                    pending = pending.subarray(n);
                    remaining -= n;
                    continue;
                }
                const end = pending.indexOf("\r\n\r\n");
                if (end < 0) {
                    assert.ok(pending.length < 16384, "missing HTTP headers");
                    return;
                }
                const header = pending.subarray(0, end + 4);
                pending = pending.subarray(end + 4);
                const text = header.toString("latin1");
                assert.doesNotMatch(text, /\r\nTransfer-Encoding:/i);
                remaining = Number(text.match(/\r\nContent-Length:\s*(\d+)\r\n/i)?.[1] ?? 0);
                if (armed && text.startsWith("POST /goform/AppCommand.xml ")) {
                    assert.ok(remaining > 0);
                    hold(header);
                    return;
                }
                upstream.write(header);
            }
        }
        function hold(header) {
            armed = false;
            client.pause();
            function accepted(req) {
                if (req.socket.remotePort !== upstream.localPort) return;
                peer.server.off("request", accepted);
                assert.equal(req.complete, false);
                held = {
                    req,
                    release() {
                        inspect(Buffer.alloc(0));
                        client.resume();
                    },
                };
            }
            peer.server.on("request", accepted);
            upstream.once("close", () => peer.server.off("request", accepted));
            upstream.write(header);
        }
        client.on("data", inspect);
    });
    relay.listen(0, host);
    await once(relay, "listening");
    return {
        target: { host, port: relay.address().port },
        arm() {
            assert.ok(!armed && !held);
            armed = true;
        },
        get incoming() {
            return held?.req;
        },
        release() {
            assert.ok(held && !held.req.destroyed);
            held.release();
            held = undefined;
        },
        close() {
            relay.close();
        },
    };
}

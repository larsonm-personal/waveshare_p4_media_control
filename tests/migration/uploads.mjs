// Two omitted body tails and one slow, complete request on disposable flash.
// Use live HTTPS sessions. Neither the test nor the client retries a POST.
import assert from "node:assert/strict";
import { once } from "node:events";
import { connect } from "node:tls";

const host = "192.0.2.2:18443";

async function open(room, client, version) {
    const socket = connect({ host: "127.0.0.1", port: room.port, rejectUnauthorized: false });
    await once(socket, "secureConnect");
    socket.on("error", () => {});
    // Make the first part valid JSON on its own. The server must still
    // read all bytes promised by Content-Length before acting on it.
    const data = JSON.stringify({ page: "scenes", version });
    const headers = [
        "POST /api/input HTTP/1.1",
        "Host: " + host,
        "Origin: https://" + host,
        "X-Puck: 1",
        "Cookie: " + client.cookie,
        "Content-Type: application/json",
        "Content-Length: " + (Buffer.byteLength(data) + 2),
        "",
        data,
    ].join("\r\n");
    let reply = "";
    const request = { socket, begin: () => socket.write(headers) };
    socket.on("data", (chunk) => {
        if (request.status !== undefined) return;
        reply += chunk.toString("latin1");
        const status = reply.match(/^HTTP\/1\.\d (\d{3}) /);
        if (status) {
            request.status = Number(status[1]);
            request.time = room.chip.emulated_us();
        }
    });
    return request;
}

export async function slowUploads(room, client) {
    const now = () => room.chip.emulated_us();
    const { dial } = await room.api("dial");
    assert.equal(dial.page, "home");
    const pending = [];
    try {
        // Both connections are warm before either body is started.
        for (let i = 0; i < 2; i++) pending.push(await open(room, client, dial.version));
        const start = now();
        for (const post of pending) post.begin();
        await room.advance(100);
        const other = await room.api("dial");
        const readerUs = now() - start;
        assert.equal(other.dial.page, "home");
        await room.until(() => pending.every((post) => post.socket.destroyed), "abandoned uploads", 6000);
        const replies = pending.map((post) => [post.status, post.time && post.time - start]);
        const doneUs = now() - start;
        console.log("abandoned", JSON.stringify({ readerUs, replies, doneUs }));
        for (const post of pending) assert.equal(post.status, 400);
        assert.ok(doneUs < 6_000_000, "two stalled requests exhausted the dashboard budget");
    } finally {
        for (const post of pending) post.socket.destroy();
    }

    const before = (await room.api("dial")).dial;
    assert.equal(before.page, "home", "an incomplete POST took effect");
    const slow = await open(room, client, before.version);
    try {
        const start = now();
        slow.begin();
        // The total exceeds two seconds. Each part still makes progress.
        await room.advance(1200);
        assert.equal(slow.status, undefined);
        slow.socket.write(" ");
        await room.advance(1200);
        assert.equal(slow.status, undefined);
        slow.socket.write(" ");
        await room.until(() => slow.status !== undefined || slow.socket.destroyed, "slow post");
        assert.equal(slow.status, 200);
        const after = await room.api("dial");
        assert.equal(after.dial.page, "scenes");
        console.log("slow", JSON.stringify({ replyUs: slow.time - start }));
    } finally {
        slow.socket.destroy();
    }
}

// Hold one exchange at a time while a second, already connected reader
// requests a full dial. All delays and limits are in guest time.
import assert from "node:assert/strict";
import { once } from "node:events";
import { connect as tcp } from "node:net";
import { connect as tls } from "node:tls";
import { settingsSwipe } from "./contact.mjs";

export async function delays(room, client, read) {
    const clock = () => room.chip.emulated_us();
    const host = "192.0.2.2:18443";
    const address = { host: "127.0.0.1", port: room.port, rejectUnauthorized: false };
    const results = [];
    for (const phase of ["idle", "handshake", "response", "headers", "body"]) {
        const dial = (await room.api("dial")).dial;
        assert.equal(dial.page, "settings");
        const raw = phase === "handshake";
        const socket = raw ? tcp(address) : tls(address);
        await once(socket, raw ? "connect" : "secureConnect");
        await room.until(() => room.connections === 2, "one warm viewer and one held connection");
        socket.on("error", () => {});
        const offset = room.board.serial.length;
        const start = clock();
        let closed, reply;
        socket.on("close", () => {
            closed = clock() - start;
        });
        socket.once("data", () => {
            reply = clock() - start;
        });
        const body = JSON.stringify({ page: "scenes", version: dial.version });
        const fields =
            "Host: " +
            host +
            "\r\nOrigin: https://" +
            host +
            "\r\nCookie: " +
            client.cookie +
            "\r\nX-Puck: 1\r\n";
        const get = "GET /api/dial HTTP/1.1\r\n" + fields;
        try {
            if (phase === "response") {
                socket.pause();
                socket.write(get + "\r\n");
            }
            if (phase === "headers") socket.write(get + "X-Test: ");
            if (phase === "body")
                socket.write(
                    "POST /api/input HTTP/1.1\r\n" +
                        fields +
                        "Content-Type: application/json\r\nContent-Length: " +
                        (Buffer.byteLength(body) + 10) +
                        "\r\n\r\n" +
                        body,
                );
            async function hold() {
                for (let i = 0; i < 5 && !socket.destroyed; i++) {
                    await room.advance(1300);
                    if (!socket.destroyed && ["headers", "body"].includes(phase)) socket.write(" ");
                }
                if (phase === "response") socket.resume();
                if (!socket.destroyed) socket.end();
            }
            await room.advance(100);
            let other;
            const [scroll] = await Promise.all([
                settingsSwipe(room, async () => {
                    other = await read(undefined, clock());
                }),
                hold(),
            ]);
            await room.until(() => closed !== undefined, "held connection closed", 3500);
            assert.ok(other.reused);
            assert.equal(other.page, "settings");
            assert.equal((await room.api("dial")).dial.page, "settings");
            await room.until(() => room.connections === 1, "only the healthy viewer remains");
            // Only the recovery image reports handlers lasting at least a second.
            const spans = [...room.board.serial.slice(offset).matchAll(/Trial handler us (\d+)/g)];
            const row = {
                longHandlersUs: spans.map((match) => Number(match[1])),
                phase,
                readerUs: other.elapsed,
                reply,
                closed,
                center: scroll.center,
                release: scroll.observations.at(-1),
            };
            results.push(row);
            console.log("hold", JSON.stringify(row));
        } finally {
            socket.destroy();
        }
        const current = (await room.api("dial")).dial;
        await room.api("input", { page: "home", version: current.version });
        const home = (await room.api("dial")).dial;
        assert.equal(home.page, "home");
        await room.api("input", { page: "settings", version: home.version });
        await room.advance(350);
    }
    assert.ok(
        results.every((r) => r.readerUs < 6_000_000),
        "viewer exceeded dashboard deadline",
    );
}

// Stop an existing local fixture, including its accepted streams. Reopen
// exactly the same endpoint so the guest gets no configuration update.
import assert from "node:assert/strict";
import { once } from "node:events";

export function outage(server) {
    const { address, port } = server.address();
    assert.equal(address, "127.0.0.1");
    const active = new Set();
    let connections = 0;
    server.on("connection", (socket) => {
        ++connections;
        active.add(socket);
        socket.once("close", () => active.delete(socket));
    });
    return {
        get connections() {
            return connections;
        },
        async stop() {
            assert.ok(server.listening);
            const done = once(server, "close");
            server.close();
            for (const socket of active) socket.destroy();
            await done;
        },
        async start() {
            assert.ok(!server.listening);
            server.listen(port, address);
            await once(server, "listening");
        },
    };
}

// Inspect Webmin with GET only. A refresh or an edit can wake a stopped
// worker so either one would invalidate an automatic-recovery check.
export async function inspect(room, label, matches, limit = 15_000) {
    const until = room.chip.emulated_us() + 1000 * limit;
    let state;
    do {
        state = await room.api("state");
        if (matches(state)) return state;
        await room.advance(350);
    } while (room.chip.emulated_us() < until);
    throw Error("Missing " + label + " " + JSON.stringify(state.readings));
}

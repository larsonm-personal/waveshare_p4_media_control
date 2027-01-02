// Compare the same signed-in viewers with one and six TLS sockets.
// Only disposable emulator peers and the standalone firmware participate.
import assert from "node:assert/strict";
import { Agent } from "node:https";
import { password } from "../standalone/board.mjs";
import { checkRetention } from "../standalone/trial/retention.mjs";
import { settingsSwipe } from "./contact.mjs";
import { sample } from "./probe.mjs";

export async function viewerCycles(room, { endpoint, sockets, timing, up, player }) {
    const { api, advance, until } = room;
    const now = () => room.chip.emulated_us();
    // Sign in over the main pool once. Reopen connections without
    // replacing any cookie, so repeated tests can detect lost sessions.
    const extra = Array.from({ length: 5 }, () => ({ cookie: "" }));
    for (const client of extra) {
        await advance(1125);
        await api("login", { password }, 200, client);
    }
    const viewers = [undefined, ...extra];
    async function readAll(cold) {
        const start = now();
        const read = (client) => room.http("/api/" + endpoint, null, {}, client);
        const replies = [];
        if (sockets === 1) {
            for (const client of viewers) replies.push(await read(client));
        } else {
            replies.push(...(await Promise.all(viewers.map(read))));
        }
        const elapsed = now() - start;
        for (const [i, reply] of replies.entries()) {
            assert.equal(reply.status, 200);
            assert.equal(reply.reused, sockets === 1 || !cold || i === 0, "unexpected viewer socket reuse");
            assert.equal(reply.content.dial.page, "settings");
            if (!cold) assert.equal(Math.round(reply.content.dial.row * 60), 153, "viewer missed swipe");
        }
        return elapsed;
    }

    async function measure(cycle, connections, details = {}) {
        await advance(500);
        const { state, heap, stack } = await sample(room, !timing, undefined, true);
        assert.equal(room.connections, connections);
        assert.equal(state.readings.tv?.model, "Test TV");
        assert.equal(state.readings.shield?.app_id, "org.app");
        assert.equal(state.readings.denon?.signal?.codec, "PCM");
        if (!cycle || details.settled) assert.equal(state.dial.row, 0);
        if (timing) assert.ok(heap.psram?.largest && stack.room && stack.web);
        console.log("pool", JSON.stringify({ cycle, sockets: connections, ...details, heap, stack }));
        return heap;
    }

    async function resetPosition() {
        for (const page of ["home", "settings"]) {
            const { dial } = await api(endpoint);
            await api("input", { page, version: dial.version });
        }
        await advance(300);
    }

    const visits = [];
    const sessions = player.state.sessions;
    const cycles = 6;
    for (let cycle = 1; cycle <= cycles; ++cycle) {
        await resetPosition();
        if (cycle === 1) await measure(0, 1);
        if (sockets === 6) {
            for (const client of extra) client.agent = new Agent({ keepAlive: true, maxSockets: 1 });
        }
        try {
            // A silent fixture would trigger Android TV's 30-second idle
            // timeout. Require a reply while new viewers negotiate TLS.
            const pings = player.state.pings;
            let open;
            const scroll = await settingsSwipe(room, async () => {
                player.heartbeat();
                open = await readAll(true);
                // Approximate the handshake window without extra connections.
                if (sockets === 1) await advance(Math.max(0, 2000 - open / 1000));
            });
            assert.equal(player.state.pings, pings + 1, "Shield heartbeat stalled");
            assert.equal(player.state.sessions, sessions, "Shield connection replaced");
            const warm = await readAll(false);
            await measure(cycle, sockets, {
                open,
                warm,
                first: scroll.first,
                center: scroll.center,
                reads: scroll.reads,
            });
        } finally {
            for (const client of extra) client.agent?.destroy();
        }
        await until(() => room.connections === 1, "extra viewer sockets closed");
        const key = await up();
        const heap = await measure(cycle, 1, key);
        if (timing) {
            visits.push({
                internalFree: heap.internal.free,
                internalLargest: heap.internal.largest,
                internalBlocks: heap.internal.blocks,
                psramFree: heap.psram.free,
                psramLargest: heap.psram.largest,
            });
            if (visits.length >= 4) checkRetention(visits.slice(-4), "viewer cycle");
        }
    }

    // Compare a settled snapshot to the original unscrolled Settings view.
    await resetPosition();
    await advance(1200);
    await measure(cycles, 1, { settled: true });

    // The old cookie must fail on the surviving socket after revocation.
    const revoked = { cookie: extra[0].cookie };
    await api("logout", {}, 200, { ...revoked });
    await api(endpoint, undefined, 401, revoked);
    await api(endpoint, undefined, 200, { cookie: extra[1].cookie });
    return cycles;
}

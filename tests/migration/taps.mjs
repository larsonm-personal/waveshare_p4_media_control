// Measure the same Home shortcut as timing.mjs with real Webmin readers.
// All times use the guest clock. Viewer time ends at the HTTP response.
import assert from "node:assert/strict";
import { trackContact } from "./contact.mjs";

async function observe(room, endpoint, client, period, start, until) {
    const now = () => room.chip.emulated_us();
    let tag, arrived;
    const connections = [];
    while (now() < until) {
        const sent = now();
        const headers = tag ? { "If-None-Match": tag } : {};
        const response = await room.http("/api/" + endpoint, null, headers, client);
        if (!response.reused) {
            connections.push({
                sent: sent - start,
                secure: response.secureAt === undefined ? null : response.secureAt - start,
                done: now() - start,
            });
        }
        if (response.status === 200) {
            const { dial } = response.content;
            assert.ok(["home", "handsets"].includes(dial.page));
            if (dial.page === "handsets") arrived ??= now() - start;
            tag = response.headers.etag;
        } else {
            assert.equal(response.status, 304);
            assert.ok(tag && response.headers.etag === tag);
        }
        const left = Math.min(sent + period * 1000, until) - now();
        if (left > 0) await room.advance(left / 1000);
    }
    return { arrived, connections };
}

export async function taps(room, endpoint, clients, required) {
    const readers = clients.length;
    for (const duration of [20, 96]) {
        for (const phase of [0, 5, 10, 15, 20, 25, 30, 35, 40]) {
            const { dial } = await room.api(endpoint);
            if (dial.page !== "home") {
                await room.api("input", { page: "home", version: dial.version });
            }
            await room.advance(240);
            const actions = [
                [phase, { x: 307, y: 75 }],
                [phase + duration, null],
            ];
            const start = room.chip.emulated_us();
            const until = start + (phase + duration + 350) * 1000;
            let seen;
            const during = async () => {
                seen = await Promise.all(
                    clients.map((client, i) => observe(room, endpoint, client, i ? 240 : 80, start, until)),
                );
            };
            const { observations, first, center, missed } = await trackContact(room, actions, during);
            const [down, up] = observations;
            const page = (await room.api(endpoint)).dial.page;
            const hit =
                page === "handsets" && !missed && first >= down && center > up && !room.board.touch.unread;
            const cue = first === undefined ? null : first - down;
            const release = center === undefined ? null : center - up;
            const viewers = seen.map(({ arrived }) => (arrived === undefined ? null : arrived - up));
            const connections = seen.map((reader) => reader.connections);
            const row = {
                endpoint,
                readers,
                duration,
                phase,
                hit,
                missed,
                cue,
                release,
                viewers,
                connections,
            };
            console.log("tap", JSON.stringify(row));
            if (required) {
                const trial = `${readers} readers, ${duration} ms contact at ${phase} ms`;
                assert.ok(hit, "missed local tap with " + trial);
                for (const delay of viewers) {
                    assert.ok(delay !== null && delay >= 0, "missing updated viewer with " + trial);
                }
            }
        }
    }
}

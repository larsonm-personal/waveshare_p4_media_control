// Repeat the six-session capacity trial in a fresh ESP-EMU process.
// Logins share one connection. Concurrent requests then grow the pool.
import assert from "node:assert/strict";
import { globalAgent } from "node:https";
import { openRoom, password } from "../standalone/board.mjs";
import { incomplete } from "../standalone/trial/leases.mjs";
import { settingsSwipe } from "./contact.mjs";
import { sample } from "./probe.mjs";
import { delays } from "./delays.mjs";
import { slowUploads } from "./uploads.mjs";

const [folder, image, ...options] = process.argv.slice(2);
for (const flag of options) assert.ok(["--state", "--timing", "--stall", "--delays"].includes(flag), flag);
const endpoint = options.includes("--state") ? "state" : "dial";
const plain = !options.includes("--timing");
const room = await openRoom(folder, image);
const clock = () => room.chip.emulated_us();

async function read(client, start) {
    const result = await room.http("/api/" + endpoint, null, {}, client);
    const elapsed = clock() - start;
    assert.equal(result.status, 200);
    assert.ok(result.content.dial.commands.length);
    assert.equal(result.content.pairing, false);
    return { elapsed, reused: result.reused, page: result.content.dial.page };
}

// A paused request keeps the TLS server occupied. Check local motion
// before it times out, then read the result with the original sessions.
async function stalled(client) {
    await room.advance(500);
    const pending = await incomplete(room, 2);
    try {
        assert.equal(pending.destroyed, false);
        const start = clock();
        let closed, other;
        pending.on("close", () => {
            closed = clock() - start;
        });
        pending.resume();
        const scroll = await settingsSwipe(room, async () => {
            other = await read(client, start);
        });
        await room.until(() => closed !== undefined, "idle HTTPS client closed", 3000);
        assert.ok(scroll.center < closed, "local feedback waited for HTTPS");
        assert.ok(other.elapsed < 3_000_000, "one abandoned request used half the dashboard budget");
        const after = await room.api(endpoint);
        assert.equal(after.dial.page, "settings");
        assert.equal(other.page, "settings");
        assert.equal(Math.round(after.dial.row * 60), 153);
        await room.api("input", { page: "home", version: after.dial.version }, 200, client);
        assert.equal((await room.api(endpoint)).dial.page, "home");
        console.log("stall", JSON.stringify({ endpoint, closed, otherUs: other.elapsed, scroll }));
    } finally {
        pending.destroy();
    }
}

async function batch(clients, name) {
    const start = clock();
    const replies = await Promise.all(clients.map((client) => read(client, start)));
    await room.advance(200);
    const { state, heap, stack } = await sample(room, plain, undefined, true);
    for (const reply of replies) assert.equal(reply.page, state.dial.page);
    const result = {
        name,
        endpoint,
        viewers: replies.length,
        opened: replies.filter((reply) => !reply.reused).length,
        lastUs: Math.max(...replies.map((reply) => reply.elapsed)),
        heap,
        stack,
    };
    console.log("viewers", JSON.stringify(result));
    if (name === "warm") assert.equal(result.opened, 0, "a warm viewer lost its connection");
    if (name === "reopen") assert.equal(result.opened, 1, "the next viewer must start a new connection");
    return state.dial;
}

try {
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "boot");
    await room.api("login", { password });
    // undefined selects the room's main login, also used for the sample.
    const clients = [undefined];
    while (clients.length < 6) {
        await room.advance(1125);
        const other = { cookie: "" };
        await room.api("login", { password }, 200, other);
        clients.push(other);
    }
    for (const n of [1, 2, 4, 6]) await batch(clients.slice(0, n), "expand");
    await batch(clients, "warm");

    // Closing sockets must release connection storage without revoking
    // sessions. Check one real input and the resulting view on a second login.
    globalAgent.destroy();
    await room.advance(1200);
    const dial = await batch([clients[0]], "reopen");
    const page = dial.page === "settings" ? "home" : "settings";
    await room.api("input", { page, version: dial.version });
    const fresh = await room.api(endpoint, undefined, 200, clients[1]);
    assert.equal(fresh.dial.page, page);
    if (options.includes("--delays")) await delays(room, clients[1], read);
    if (options.includes("--stall")) {
        assert.equal(page, "settings");
        await stalled(clients[1]);
        await slowUploads(room, clients[1]);
    }
    console.log("All six readers and input after reconnect passed.");
} finally {
    globalAgent.destroy();
    await room.stop();
}

process.exit(0);

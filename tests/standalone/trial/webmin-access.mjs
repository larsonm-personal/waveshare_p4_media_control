// Exercise a direct address change while the local login is visible.
// Only the fixture station changes. Keep credentials and pixels out of logs.
import assert from "node:assert/strict";
import { Agent } from "node:https";
import { openRoom, password } from "../board.mjs";
import { phoneSetup } from "./phone.mjs";

const [folder, image] = process.argv.slice(2);
const room = await openRoom(folder, image);
const { board, api, advance, until } = room;
const { touch } = phoneSetup(room);
const now = () => room.chip.emulated_us();
const visitor = { cookie: "", agent: new Agent({ keepAlive: true, maxSockets: 1, maxCachedSessions: 0 }) };
const request = (name, body, status = 200) => api(name, body, status, visitor);

// Compare the opaque middle of the password card, excluding the network
// address and signal bars outside it. Do not serialize private scanlines.
function center() {
    const rows = [];
    for (let y = 155; y < 315; ++y) {
        const offset = (y * 466 + 65) * 2;
        rows.push(board.pixels.subarray(offset, offset + 336 * 2));
    }
    return Buffer.concat(rows);
}

async function login() {
    const start = now();
    const response = await room.http("/api/login", { password }, {}, visitor);
    const signedIn = now();
    assert.equal(response.status, 200);
    assert.ok(!response.reused && response.secureAt >= start && response.secureAt <= signedIn);
    const first = await room.http("/api/dial", undefined, {}, visitor);
    assert.equal(first.status, 200);
    assert.ok(first.reused, "first dial read lost the login connection");
    assert.equal(first.content.pairing, false);
    console.log(
        "Webmin guest us",
        JSON.stringify({
            handshake: response.secureAt - start,
            loginAfterHandshake: signedIn - response.secureAt,
            warmDial: now() - signedIn,
        }),
    );
    return first.content.dial;
}

async function lease(host, bars) {
    const at = board.serial.length;
    room.trial([0, host, 0, bars, 0, 0]);
    const changes = () => board.serial.slice(at);
    await until(() => changes().includes("Trial lease " + host + " 0 " + bars), "station change", 18000);
    return changes;
}

try {
    await until(() => board.ready && board.serial.includes("Webmin ready"), "listener", 24000);
    const initial = await login();
    const fingerprint = room.fingerprint;
    assert.ok(fingerprint);
    assert.equal(initial.page, "network");
    await advance(1100);
    const opened = await request("allow-pairing", { allow: true, password });
    assert.ok(opened.pairing);
    await advance(350);
    const hidden = center();
    await touch(233, 289);
    const shown = center();
    assert.ok(!shown.equals(hidden), "local tap did not reveal the password");

    const signal = await lease(2, 1);
    await advance(400);
    assert.ok((await request("state")).pairing);
    assert.ok(!signal().includes("Webmin ready"));
    assert.ok(shown.equals(center()), "signal change disturbed the local reveal");

    // First change address directly. Then lose Wi-Fi and return at
    // that same address with another active setup window and reveal.
    for (const offline of [false, true]) {
        if (offline) {
            const down = await lease(0, 0);
            await advance(500);
            assert.ok(!down().includes("Webmin ready"));
            assert.ok(!shown.equals(center()), "password still visible offline");
        }
        const address = await lease(3, 1);
        await until(() => address().includes("Webmin ready"), "replacement listener", 18000);
        room.address("192.0.2.3");
        await advance(500);
        assert.ok(!shown.equals(center()), "password still visible after station change");
        // Reconnect with the old cookie on a new socket, even when
        // the original address still reaches the same puck.
        visitor.agent.destroy();
        await request("state", undefined, 401);
        visitor.agent.destroy();
        const fresh = await login();
        assert.ok(room.fingerprint === fingerprint, "network change replaced the device identity");
        assert.equal(fresh.page, "network");
        if (!offline) {
            await advance(1100);
            assert.ok((await request("allow-pairing", { allow: true, password })).pairing);
            await touch(233, 289);
            assert.ok(shown.equals(center()), "a fresh tap did not restore the local reveal");
        }
    }
    const fresh = (await request("dial")).dial;
    const start = now();
    const command = await room.http("/api/input", { version: fresh.version, page: "home" }, {}, visitor);
    assert.equal(command.status, 200);
    assert.ok(command.reused);
    assert.equal(command.content.dial.page, "home");
    console.log("Warm Home command (guest us)", now() - start);
    assert.equal((await request("dial")).dial.page, "home");
    console.log("Direct address change and same-address rejoin retired setup, login and local reveal.");
} finally {
    visitor.agent.destroy();
    await room.stop();
}
process.exit(0);

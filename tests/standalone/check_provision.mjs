// The isolated network trial keeps the virtual wire while the room
// switches from LAN to setup-only HTTPS, then restores its station.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { phoneSetup } from "./trial/phone.mjs";
import { webcrypto } from "node:crypto";
import { runInNewContext } from "node:vm";

const [folder, image] = process.argv.slice(2);
const drive = new Map();
const room = await openRoom(folder, image, { drive });
const value = { ssid: "Second fixture", password: "plain:phone test", time_server: "192.0.2.3" };
const { touch, open, openOffline } = phoneSetup(room);
const corrected = { ...value, password: "second phone test" };
let joins = 0;
const login = async () => {
    const count = ++joins;
    await room.until(() => room.board.serial.split("Webmin ready").length > count, "room listener", 18000);
    if (count > 1) await room.api("state", undefined, 401);
    await room.api("login", { password });
    const { dial } = await room.api("dial");
    if (dial.page !== "network") await room.api("input", { version: dial.version, page: "network" });
    await room.advance(420);
    return (await room.api("state")).dial;
};
const own = "a".repeat(24);
const other = { "X-Puck-Request": "b".repeat(24) };
const post = async (body, expected = 200, extra = {}) => {
    const { status, content } = await room.http("/api/wifi", body, { "X-Puck-Request": own, ...extra });
    assert.equal(status, expected, content.error ?? String(status));
    const reply = JSON.stringify(content);
    assert.ok(
        !reply.includes(value.password) && !reply.includes(corrected.password) && !reply.includes(value.ssid),
    );
    return content;
};
// Use the setup script served by the guest. Only the first submission
// drops its reply. A reload must recover the code without resending Wi-Fi.
async function usePhone(script, storageEnabled) {
    const saved = new Map();
    const requests = [];
    let expected;
    const storage = {
        getItem: (key) => saved.get(key),
        setItem: (key, data) => saved.set(key, data),
        removeItem: (key) => saved.delete(key),
    };
    async function page(sessionStorage) {
        const elements = { ssid: {}, clock: {} };
        const getElementById = (key) => (elements[key] ??= {});
        await runInNewContext(script, {
            window: new EventTarget(),
            document: { getElementById },
            sessionStorage,
            AbortController,
            clearTimeout,
            setTimeout,
            crypto: webcrypto,
            async fetch(path, options) {
                const body = options.body && JSON.parse(options.body);
                const result = await room.http(path, body, options.headers);
                requests.push({
                    method: options.method ?? "GET",
                    tag: options.headers["X-Puck-Request"],
                    status: result.status,
                });
                if (body) {
                    expected = result.content.code;
                    throw Error("Dropped reply");
                }
                return { ok: result.status === 200, status: result.status, json: () => result.content };
            },
        });
        return elements;
    }
    const first = await page(storageEnabled ? storage : undefined);
    assert.equal(first.review.disabled, false);
    first.password.value = value.password;
    first.password.type = "text";
    first.ssid.value = value.ssid;
    first.clock.value = value.time_server;
    await first.network.onsubmit({ preventDefault() {} });
    assert.equal(first.password.value, "");
    assert.equal(first.password.type, "password");
    assert.equal(first.check.hidden, false);
    assert.match(expected, /^\d{6}$/);
    const tag = requests[1].tag;
    assert.match(tag, /^[0-9a-f]{24}$/);
    assert.deepEqual([...saved.values()], storageEnabled ? [tag] : []);
    const otherTab = await page(undefined);
    assert.match(otherTab.message.textContent, /Another form/);
    assert.ok(otherTab.review.disabled);
    assert.equal(otherTab.code, undefined);
    let restored = first;
    if (storageEnabled) restored = await page(storage);
    else await first.check.onclick();
    assert.equal(restored.code.textContent, expected);
    assert.deepEqual(requests, [
        { method: "GET", tag: undefined, status: 200 },
        { method: "POST", tag, status: 200 },
        { method: "GET", tag: undefined, status: 409 },
        { method: "GET", tag, status: 200 },
    ]);
    return tag;
}
async function enter(storageEnabled) {
    await open();
    // The old dashboard cookie and remote actions are useless on this network.
    await room.api("state", undefined, 404);
    await room.api("input", { page: "home" }, 404);
    await post(value, 403);
    const page = await room.http("/");
    assert.equal(page.status, 200);
    assert.equal(page.headers["cache-control"], "no-store");
    assert.match(page.content.toString(), /Connect to Wi-Fi/);
    assert.match(page.headers["set-cookie"][0], /^puck_setup=.+; Path=\/; HttpOnly; Secure; SameSite=Strict/);
    assert.doesNotMatch(page.content.toString(), /room.js/);
    assert.equal((await room.http("/setup.css")).status, 200);
    const script = await room.http("/setup.js");
    assert.equal(script.status, 200);
    const before = Buffer.from(room.board.pixels);
    await touch(316, 350);
    assert.ok(!before.equals(room.board.pixels), "Local certificate is missing");
    await touch(233, 358);
    assert.ok(before.equals(room.board.pixels), "Cannot return to setup");
    await post(value, 403, { Origin: "https://other.invalid" });
    await post(value, 403, { "X-Puck": "0" });
    await post(value, 409, { "X-Puck-Request": "" });
    await post(value, 409, { "X-Puck-Request": "bad" });
    await post({ ...value, password: "short" }, 400);
    await post({ ...value, ssid: "a".repeat(1100) }, 400);
    await post({ ...value, time_server: "localhost" }, 400);
    assert.equal((await post()).code, null);
    const tag = await usePhone(script.content.toString(), storageEnabled);
    const original = { "X-Puck-Request": tag };
    const challenge = await post(undefined, 200, original);
    assert.match(challenge.code, /^\d{6}$/);
    // Two tabs use the same setup cookie. Only the tab that submitted
    // this form can recover its result after a lost response.
    const pending = await post(undefined, 409, other);
    assert.equal(pending.code, undefined);
    await post(undefined, 409, { "X-Puck-Request": "" });
    await post({ ...value, ssid: "Replacement" }, 409, other);
    await post({ ...value, ssid: "Replacement" }, 409);
    assert.deepEqual(
        await post(undefined, 200, original),
        challenge,
        "Read after a lost reply must be stable",
    );
    await room.advance(420);
    assert.ok(!before.equals(room.board.pixels));
}
// A lease describes what the radio sees. Only a local save may change
// the allowed Wi-Fi, even when the address and subnet stay the same.
async function changeLease(network, host = 2) {
    const count = () => room.board.serial.split("Trial lease ").length - 1;
    const before = count();
    room.trial([0, host, 0, 3, 0, network]);
    await room.until(() => count() > before, "station observation");
}
const attempts = () => room.board.serial.split("Trial listener attempt").length - 1;
async function rejectOtherNetwork(approved) {
    const before = attempts();
    await changeLease(1 - approved);
    await room.advance(2100);
    assert.equal(attempts(), before, "A different SSID started Webmin without local approval");
    await changeLease(approved);
    const dial = await login();
    assert.ok(JSON.stringify(dial).includes(approved ? value.ssid : "Puck fixture"));
}
// A stored passphrase no longer works. The virtual cable still carries
// HTTPS for the setup network, but the station has no address.
async function recoverOffline() {
    const before = attempts();
    await changeLease(1, 0);
    console.log("Station lease removed. Opening the local setup panel.");
    let previous;
    for (const save of [false, true]) {
        const start = room.board.serial.length;
        await openOffline();
        await room.until(
            () => room.board.serial.slice(start).includes("Server listening on port 18443"),
            "offline setup listener",
            3000,
        );
        // Compare only the temporary password line in memory. Never print
        // pixels or include them in an assertion diff.
        const line = Buffer.from(room.board.pixels.subarray(932 * 207, 932 * 231));
        assert.ok(!previous?.equals(line), "Repeated setup displayed the same password");
        previous = line;
        await room.api("state", undefined, 404);
        // Even the last setup cookie cannot submit to a new invitation.
        await post(corrected, 403);
        const page = await room.http("/");
        assert.equal(page.status, 200);
        assert.match(page.content.toString(), /Connect to Wi-Fi/);
        const prior = room.flash.nvs;
        const challenge = await post(corrected);
        assert.match(challenge.code, /^\d{6}$/);
        await room.advance(420);
        await touch(save ? 316 : 150, 350, 2500);
        assert.equal(!prior.equals(room.flash.nvs), save, "Only local Save should change storage");
        assert.equal(attempts(), before, "Closing setup started Webmin without a station lease");
    }
    await rejectOtherNetwork(1);
    console.log("Offline phone setup cancelled and reopened. Webmin waited for an approved station lease.");
}
try {
    const original = await login();
    assert.ok(JSON.stringify(original).includes("Puck fixture"));
    const identity = room.fingerprint;
    await enter(false);
    await touch(150, 350);
    assert.ok(JSON.stringify(await login()).includes("Puck fixture"));
    await rejectOtherNetwork(0);
    await enter(true);
    await touch(316, 350);
    assert.ok(JSON.stringify(await login()).includes(value.ssid));
    await rejectOtherNetwork(1);
    await room.api("wifi", value, 403);
    await recoverOffline();
    for (const entry of [value, corrected]) {
        for (const bytes of [...drive.values(), room.flash.nvs]) {
            assert.equal(bytes.includes(entry.password), false, "A plaintext credential escaped");
        }
        assert.ok(!room.board.serial.includes(entry.password));
    }
    const saved = room.flash;
    await room.stop();
    const again = await openRoom(folder, image, { drive, saved, lease: { ssid: value.ssid } });
    try {
        await again.until(() => again.board.serial.includes("Webmin ready"), "saved network", 18000);
        await again.api("login", { password });
        assert.equal(again.fingerprint, identity);
        await again.api("state");
        console.log(
            "Passed setup-only HTTPS, validation, cancellation, local join, rejected SSID changes and reboot.",
        );
    } finally {
        await again.stop();
    }
} catch (error) {
    console.error(error.message, room.board.serial.slice(-620));
    process.exit(1);
}
process.exit(0);

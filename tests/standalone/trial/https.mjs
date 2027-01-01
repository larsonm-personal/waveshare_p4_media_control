// Every service and DNS answer is synthetic. Exercise the firmware's
// actual resolver, certificate checks, clock and authenticated HTTP path.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { resolver } from "../../../desktop/firmware/emulator/resolver.mjs";
import { assistant, token } from "../assistant.mjs";
import { openRoom, password } from "../board.mjs";
import { inspect, outage } from "../outage.mjs";

const [folder, image, keys, untrustedCert, untrustedKey] = process.argv.slice(2);
const gateway = "192.0.2.1";
const auth = { origin: "https://ha.fixture.test:8123", attempt: "tls" };
const peers = new Map();
let address,
    room,
    queries = 0,
    syncs = 0;

async function add(ip, label) {
    const tls = label
        ? { cert: readFileSync(join(keys, label + ".pem")), key: readFileSync(join(keys, label + ".key")) }
        : { cert: readFileSync(untrustedCert), key: readFileSync(untrustedKey) };
    const peer = await assistant(tls);
    peer.failed = 0;
    peer.server.on("tlsClientError", () => ++peer.failed);
    peer.link = outage(peer.server);
    peers.set(ip, peer);
    return peer;
}
const initial = await add("192.0.2.12", "valid");
const expired = await add("192.0.2.13", "expired");
const wrong = await add("192.0.2.14", "wrong");
const renewed = await add("192.0.2.15", "renewed");
const untrusted = await add("192.0.2.16");
const route = (ip, port) => port === 8123 && peers.get(ip)?.target;
const query = resolver(
    gateway,
    (ip) => peers.has(ip),
    async (name) => {
        assert.equal(name, "ha.fixture.test");
        ++queries;
        if (!address) throw Object.assign(Error("Synthetic DNS failure"), { code: "EAI_AGAIN" });
        return [{ address }];
    },
);
function datagram(request, reply) {
    if (request.port === 53) {
        void query(request, reply);
        return;
    }
    if (request.port !== 123 || request.host !== gateway || request.data.length < 48) return;
    const response = Buffer.alloc(48);
    response[0] = 0x24; // NTPv4 server
    response[1] = 2;
    request.data.copy(response, 24, 40, 48);
    const seconds = Math.floor(Date.now() / 1000) + 2208988800;
    for (const offset of [16, 32, 40]) response.writeUInt32BE(seconds, offset);
    ++syncs;
    reply(gateway, 123, response);
}

async function boot(saved, epoch) {
    room = await openRoom(folder, image, { lease: { epoch }, saved, datagram, route });
    await room.until(() => room.board.serial.includes("Webmin ready"), "HTTPS listener retry");
    assert.equal(room.board.serial.match(/Trial listener attempt/g)?.length, 2);
    await room.api("login", { password });
    await room.advance(1100);
}
async function enroll(value) {
    await room.api("allow-pairing", { allow: true, password });
    await room.operation("switches", { ...auth, token: value });
    await room.operation("assign", { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } });
}
const reading = (v) => v.readings.home_assistant?.sub_a?.state;
const checking = (v) => /certificate and clock/i.test(v.readings.home_assistant_notice ?? "");
async function invalid(ip, peer) {
    const count = peer.failed;
    address = ip;
    await room.until(() => peer.failed > count, "rejected peer at " + ip, 32000);
    const view = await inspect(room, "certificate notice", checking);
    assert.ok([undefined, "unavailable"].includes(reading(view)));
    assert.equal(peer.control.attempts, 0);
}

try {
    address = "192.0.2.12";
    await boot(undefined, Math.floor(Date.now() / 1000));
    await enroll(token);
    await inspect(room, "verified peer", (v) => reading(v) === "off");
    assert.ok(queries && initial.reads.length);
    const old = queries;
    await initial.link.stop();
    address = null;
    await room.until(() => queries > old, "new lookup after endpoint failure", 24000);
    await inspect(room, "DNS outage", (v) => /unreachable/i.test(v.readings.home_assistant_notice ?? ""));
    console.log("A verified session recovered its listener. An unresolved name suspended HA.");

    await invalid("192.0.2.13", expired);
    await invalid("192.0.2.14", wrong);
    await invalid("192.0.2.16", untrusted);
    address = "192.0.2.15";
    renewed.devices["switch.first"] = "on";
    await inspect(room, "renewed certificate and changed address", (v) => reading(v) === "on", 25000);
    for (const peer of [expired, wrong, untrusted]) assert.equal(peer.control.attempts, 0);
    console.log(
        "Expired, wrong-name and untrusted peers saw zero HTTP requests. A renewed certificate worked.",
    );

    const replacement = "fixture-replacement-HA";
    renewed.control.expected = replacement;
    await inspect(room, "revoked token", (v) =>
        /access.*Refresh/i.test(v.readings.home_assistant?.error ?? ""),
    );
    const count = renewed.control.attempts;
    await room.advance(12500);
    assert.equal(renewed.control.attempts, count);
    await enroll(replacement);
    const view = await inspect(room, "new credential", (v) => reading(v) === "on");
    assert.ok(!JSON.stringify(view).includes(replacement));
    console.log("Revocation stopped polling. Explicit replacement restored the verified account.");

    const saved = room.flash;
    await room.stop();
    const before = renewed.control.attempts;
    await boot(saved, 0);
    const waiting = await inspect(room, "clock required", checking, 20000);
    assert.deepEqual(waiting.checked, {}, "Boot uptime was presented as the last read date");
    assert.equal(waiting.clock, "waiting");
    assert.equal(renewed.control.attempts, before);
    room.trial([0, 255, 0, 0, 0, 0]);
    await room.until(() => syncs > 0, "NTP query", 12000);
    const recovered = await inspect(room, "reading after time sync", (v) => reading(v) === "on", 30000);
    assert.equal(recovered.clock, "set");
    assert.ok(recovered.checked.home_assistant >= Date.UTC(2026, 0, 1) / 1000);
    assert.ok(renewed.control.attempts > before);
    for (const peer of peers.values()) assert.deepEqual(peer.writes, []);
    for (const secret of [token, replacement]) assert.ok(!room.board.serial.includes(secret));
    console.log(
        "An unset clock withheld credentials. A simulated time response restored HTTPS without a reboot.",
    );
    process.exit(0);
} catch (e) {
    console.error(e, room?.board.serial.slice(-1250));
    process.exit(1);
}

import assert from "node:assert/strict";
import { password, openRoom } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { ownerWindow } from "../migration/probe.mjs";

const [folder, image] = process.argv.slice(2);
const denon = await receiver();
const traffic = [];
const route = (ip, port) => (ip === "192.0.2.10" && port === 8080 ? denon.target : null);
function label(name) {
    return Buffer.concat([Buffer.of(name.length), Buffer.from(name)]);
}
function dns(name) {
    return Buffer.concat([...name.split(".").map(label), Buffer.of(0)]);
}
function record(name, type, data) {
    return Buffer.concat([dns(name), Buffer.of(0, type, 0, 1, 0, 0, 0, 120, 0, data.length), data]);
}
// Synthetic DNS-SD service with an address supplied by the LAN. An
// advertised URL must never redirect the picker to a different machine.
function replyPacket(service, title, port, ip) {
    const kind = service + "._tcp.local";
    const instance = title + "." + kind;
    const host = title + ".local";
    return Buffer.concat([
        Buffer.from("000084000000000100000003", "hex"),
        record(kind, 12, dns(instance)),
        record(instance, 33, Buffer.concat([Buffer.of(0, 0, 0, 0, port >>> 8, port & 255), dns(host)])),
        record(instance, 16, label("internal_url=https://example.invalid")),
        record(host, 1, Buffer.from(ip.split(".").map(Number))),
    ]);
}
function datagram({ host, port, data }, reply) {
    if (port === 1900 && host === "239.255.255.250") {
        traffic.push("SSDP");
        const answer = Buffer.from(
            "HTTP/1.1 200 OK\r\n" +
                data
                    .toString()
                    .split("\r\n")
                    .find((s) => s.startsWith("ST: ")) +
                "\r\n\r\n",
        );
        if (answer.includes("lge-com")) {
            reply("192.0.2.20", 1900, answer);
            reply("192.0.2.20", 1900, answer);
            reply("198.51.100.22", 1900, answer);
        } else if (answer.includes("denon")) reply("192.0.2.10", 1900, answer);
    } else if (port === 5353 && host === "224.0.0.251") {
        for (const [service, title, endpoint, ip] of [
            ["_androidtvremote2", "Shield", 6466, "192.0.2.15"],
            ["_home-assistant", "House", 8123, "192.0.2.12"],
        ])
            if (data.includes(service)) {
                traffic.push(service);
                reply(ip, port, replyPacket(service, title, endpoint, ip));
            }
    }
}
const s = await openRoom(folder, image, { route, datagram });
try {
    await s.until(() => s.board.serial.includes("Webmin ready") && s.board.ready, "startup");
    await s.api("login", { password });
    await s.api("discover", { device: "all" }, 403);
    await s.advance(1100);
    await s.api("allow-pairing", { allow: true, password });
    const { devices, failed } = await s.operation("discover", { device: "all" });
    assert.deepEqual(failed, []);
    assert.deepEqual(devices.map((item) => item.device).sort(), ["denon", "home_assistant", "shield", "tv"]);
    const find = (kind) => devices.find((item) => item.device === kind);
    assert.equal(find("denon").model, "AVR-X3900H");
    assert.equal(find("tv").host, "192.0.2.20");
    assert.equal(find("shield").host, "192.0.2.15");
    assert.equal(find("home_assistant").origin, "https://192.0.2.12:8123");
    assert.deepEqual(denon.state.writes, []);
    assert.equal(denon.state.reads, 0);
    assert.equal((await s.api("state")).connected.denon, false);
    console.log(
        "Firmware discovered all four fixtures without pairing, leaving the LAN or sending commands.",
    );

    const picker = async () => {
        const { dial } = await s.api("state");
        const next = await s.api("input", { page: "pairing", version: dial.version });
        assert.equal(next.dial.page, "pairing");
        return next.dial.version;
    };
    const first = "touch 233 143 233 143";
    await s.api("input", { version: await picker(), gesture: first });
    await s.api("allow-pairing", { allow: false });
    await s.advance(650);
    const denied = await s.api("state");
    assert.equal(denied.connected.denon, false);
    assert.match(JSON.stringify(denied.dial.commands), /Setup closed/);
    await s.api("input", { version: denied.dial.version, gesture: first }, 403);
    await picker();
    const tap = async (y) => {
        s.board.pointer({ x: 233, y });
        s.board.pointer(null);
        await s.advance(420);
    };
    await tap(143);
    let current;
    for (let i = 0; i < 64; ++i) {
        current = await s.api("state");
        if (JSON.stringify(current.dial.commands).includes("Open device form")) break;
        await s.advance(150);
    }
    assert.match(JSON.stringify(current.dial.commands), /IP ending in .10/);
    await tap(143);
    assert.match(JSON.stringify((await s.api("state")).dial.commands), /Verify and save/);
    const pairing = await ownerWindow(s, "local-pair");
    await tap(203);
    for (let i = 0; i < 32; ++i) {
        current = await s.api("state");
        if (current.connected.denon) break;
        await s.advance(180);
    }
    assert.equal(current.connected.denon, true);
    await pairing?.("pair");
    assert.equal(current.pairing, false);
    assert.deepEqual(denon.state.writes, []);
    console.log("Remote discovery lost its window. Local discovery, review and save remained independent.");
} catch (error) {
    console.error(traffic, s.board.serial.slice(-500));
    throw error;
} finally {
    await s.stop();
    denon.close();
}
process.exit(0);

// Exercise the same virtual cable as ESP-EMU with a second lwIP stack.
// No device, operating system DNS query or external socket is involved.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:net";
import { createStack } from "../../third_party/web/network.mjs";
import { storage } from "../../desktop/firmware/emulator/storage.mjs";
import { link } from "../../desktop/firmware/emulator/network.mjs";
import { resolver } from "../../desktop/firmware/emulator/resolver.mjs";

const guest = "192.0.2.2",
    gateway = "192.0.2.1";
const peers = new Map();
const server = createServer((socket) => socket.end(Buffer.of(12)));
const other = createServer((socket) => socket.end(Buffer.of(13)));
for (const [host, peer] of [
    ["192.0.2.12", server],
    ["192.0.2.13", other],
]) {
    peer.listen(0, "127.0.0.1");
    await once(peer, "listening");
    peers.set(host, { host: "127.0.0.1", port: peer.address().port });
}

let calls = 0,
    reply;
const lookup = resolver(
    gateway,
    (host) => peers.has(host),
    async (name) => {
        assert.equal(name, "ha.fixture.test");
        ++calls;
        return [{ address: "203.0.113.5" }, { address: calls === 1 ? "192.0.2.12" : "192.0.2.13" }];
    },
);
const question = Buffer.from("765401000001000000000000026861076669787475726504746573740000010001", "hex");
async function ask(data, host = gateway) {
    reply = undefined;
    await lookup({ host, port: 53, data }, (ip, port, answer) => {
        assert.equal(ip, gateway);
        assert.equal(port, 53);
        reply = answer;
    });
    return reply;
}
assert.equal(await ask(question, guest), undefined);
assert.equal(await ask(question.subarray(0, 14)), undefined);
assert.equal(await ask(Buffer.alloc(1024)), undefined);
assert.equal(calls, 0);
for (const ip of peers.keys()) {
    const answer = await ask(question);
    assert.equal(answer.readUInt16BE(0), 0x7654);
    assert.equal(answer.readUInt16BE(6), 1);
    assert.equal(answer.subarray(-4).join("."), ip);
}

const station = { ip: guest, gateway, ssid: "Test network" };
const media = storage({ station, drive: new Map([["puck.json", Buffer.from("{}")]]) });
const host = await link({
    guest,
    gateway,
    prefix: 24,
    storage: media,
    route: (ip, port) => port === 8123 && peers.get(ip),
});
const stack = await createStack({ initializeLoopback: false });
const tun = await stack.interfaces.createTun({ ip: guest + "/24" });
const input = tun.writable.getWriter();
let partial = "";
let flash = media.prepare(Buffer.from("app"));
const wire = host.attach({
    flash_state: () => Buffer.from(flash),
    load_firmware(next) {
        flash = next;
    },
    uart_input(line) {
        partial += line.toString().slice(1).trim();
        if (line[0] === 61) {
            void input.write(Buffer.from(partial, "hex"));
            partial = "";
        }
        queueMicrotask(() => wire.receive("IP ready\n"));
    },
});
// Initial attachment keeps the prepared image. Later resets replace
// only the virtual seed, preserving the current flash and drive bytes.
const initial = flash;
wire.reset();
assert.equal(flash, initial);
flash[0x9000] = 12;
wire.reset();
const seed = flash.length - 2 * 1024 * 1024 + 12 + Buffer.byteLength(JSON.stringify(station));
assert.ok(flash.subarray(0, seed).equals(initial.subarray(0, seed)));
assert.ok(!flash.subarray(seed, seed + 48).equals(initial.subarray(seed, seed + 48)));
assert.ok(flash.subarray(seed + 48).equals(initial.subarray(seed + 48)));
wire.receive("IP ready\n");
void tun.readable.pipeTo(
    new WritableStream({
        write(packet) {
            wire.receive("IP " + Buffer.from(packet).toString("hex") + "\n");
        },
    }),
);
async function sample(id) {
    const stream = await stack.tcp.connect({ host: "192.0.2." + id, port: 8123 });
    const { value } = await stream.readable.getReader().read();
    assert.equal(value?.[0], id);
    await stream.close();
}
const timer = setTimeout(() => assert.fail("Virtual relay stalled"), 10000);
for (const ids of [
    [12, 13],
    [13, 12, 12, 13],
])
    await Promise.all(ids.map(sample));
clearTimeout(timer);
console.log("DNS followed allowed changes. Simultaneous same-port connections reached separate peers.");
process.exit(0);

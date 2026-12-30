// The virtual board runs on its own thread. Its only application-facing
// interfaces are the panel, GPIO and a raw TCP connection into guest lwIP.
import { parentPort as port, workerData } from "node:worker_threads";
import { once } from "node:events";
import { openPuck } from "../emulator/open.mjs";
import { link, advanceNetwork } from "../emulator/network.mjs";
import { storage } from "../emulator/storage.mjs";
import { flashFile } from "./disk.mjs";
import { virtualDisk } from "./usb.mjs";
import { resolver } from "../emulator/resolver.mjs";
import { multicast } from "../emulator/datagram.mjs";
import { subnet } from "./lan.mjs";

const { station, folder, image, path } = workerData;
const { gateway, allowed } = subnet(station);
const disk = virtualDisk(flashFile(path), workerData.restore);
const media = storage({
    station: { ...station, gateway, epoch: Math.floor(Date.now() / 1000) },
    ...disk,
});
const discover = multicast(station.ip, allowed);
const reachable = (host) => allowed(host) && host !== station.ip;
const resolve = resolver(gateway, reachable);
const adapter = await link({
    guest: station.ip,
    gateway,
    prefix: station.prefix,
    storage: media,
    datagram(request, reply) {
        if (request.port === 53) void resolve(request, reply);
        else discover(request, reply);
    },
    route: (host, port) => (reachable(host) ? { host, port, localAddress: station.ip } : null),
});
const { board } = await openPuck(folder, image, { peer: adapter.attach, prepare: media.prepare });
const server = adapter.forward(18443, (ip) => ip === "127.0.0.1");
server.listen(0, "127.0.0.1");
await once(server, "listening");

let last = -1,
    online = false,
    viewers = false;
port.on("message", (event) => {
    if (event.type === "usb") {
        event.reply.postMessage(disk.edit(event));
        event.reply.close();
        return;
    }
    if (event.type === "monitor") {
        viewers = event.active;
        last = -1;
    }
    if (!board.ready) return;
    if (event.type === "turn" && Number.isInteger(event.steps) && Math.abs(event.steps) <= 24)
        board.turn(event.steps);
    if (event.type === "release") board.pointer(null);
    if (event.type === "touch" && [event.x, event.y].every(Number.isInteger)) {
        const fit = (n) => Math.min(465, Math.max(0, n));
        board.pointer({ x: fit(event.x), y: fit(event.y) });
    }
    if (event.type === "power") board.powerKey();
});
let sent = 0;
for (;;) {
    await advanceNetwork(board);
    if (
        board.serial.includes("Room startup failed") ||
        /panic'ed|Guru Meditation|abort\(\)/.test(board.serial)
    )
        throw Error("The P4 stopped during startup or a device operation.");
    if (!online && /Webmin ready|Webmin unavailable/.test(board.serial)) {
        online = true;
        port.postMessage({
            type: "boot",
            port: board.serial.includes("Webmin ready") ? server.address().port : null,
        });
    }
    const lines = board.serial.slice(sent).split("\n");
    sent = board.serial.length - lines.pop().length;
    for (const line of lines) {
        if (line.startsWith("OUTPUT ")) port.postMessage({ type: "output", line: line.slice(7) });
        const repair = /^USB repair ([a-z0-9_-]{1,64})\r?$/.exec(line);
        if (repair) disk.repairs.add(repair[1]);
    }
    if (sent > 16384) {
        board.serial = board.serial.slice(sent);
        sent = 0;
    }
    if (viewers && last !== board.frames && board.ready) {
        const pixels = board.pixels.slice();
        port.postMessage({ type: "screen", pixels }, [pixels.buffer]);
        last = board.frames;
    }
}

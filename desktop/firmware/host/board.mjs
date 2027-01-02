// The virtual board runs on its own thread. Its only application-facing
// interfaces are the panel, GPIO and a raw TCP connection into guest lwIP.
import { parentPort as port, workerData } from "node:worker_threads";
import { openGuest } from "../emulator/guest.mjs";
import { isolated, lease } from "./isolated.mjs";
import { advanceNetwork } from "../emulator/network.mjs";
import { storage } from "../emulator/storage.mjs";
import { flashFile } from "./disk.mjs";
import { virtualDisk } from "./usb.mjs";
import { resolver } from "../emulator/resolver.mjs";
import { multicast } from "../emulator/datagram.mjs";
import { subnet } from "./lan.mjs";

function wifiNetwork(station) {
    const { gateway, allowed } = subnet(station);
    const discover = multicast(station.ip, allowed);
    const reachable = (host) => allowed(host) && host !== station.ip;
    const resolve = resolver(gateway, reachable);
    return {
        station: { ...station, gateway },
        datagram(request, reply) {
            if (request.port === 53) void resolve(request, reply);
            else discover(request, reply);
        },
        route: (host, port) => (reachable(host) ? { host, port, localAddress: station.ip } : null),
    };
}

const { folder, image, path, room } = workerData;
const network = room
    ? { station: lease, ...isolated(room.peers, room.wifi) }
    : wifiNetwork(workerData.station);
const disk = virtualDisk(flashFile(path), workerData.restore);
const media = storage({
    station: { ...network.station, epoch: Math.floor(Date.now() / 1000) },
    entropy: room?.entropy,
    ...disk,
});
const { board, server } = await openGuest(folder, image, network.station, media, network);

let last = -1,
    online = false,
    viewers = false;
port.on("message", (event) => {
    if (event.type === "usb") {
        if (room && event.action === "idle") {
            event.reply.postMessage({
                idle:
                    online &&
                    board.ready &&
                    !board.queue.length &&
                    !board.touch.contact &&
                    !board.touch.unread &&
                    !board.pin &&
                    !disk.restarting,
            });
        } else event.reply.postMessage(disk.edit(event));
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
let permit;
function requestSlice(ms) {
    const result = Promise.withResolvers();
    permit = result.resolve;
    port.postMessage({ type: "elapsed", ms });
    return result.promise;
}
if (room)
    port.on("message", (event) => {
        if (event.type === "slice") permit(event);
    });
let sent = 0,
    webReady;
let budget = 0,
    fast = false,
    elapsed = 0;
for (;;) {
    if (room && elapsed >= budget) {
        const slice = await requestSlice(Math.floor(elapsed));
        elapsed %= 1;
        budget = slice.ms;
        fast = slice.fast;
    }
    const before = board.chip.emulated_us();
    await advanceNetwork(board, fast);
    if (room) elapsed += Math.max(0, board.chip.emulated_us() - before) / 1000;
    if (
        board.serial.includes("Room startup failed") ||
        /panic'ed|Guru Meditation|abort\(\)/.test(board.serial)
    )
        throw Error("The P4 stopped during startup or a device operation.");
    // A fresh puck may announce Webmin before its first display frame.
    // Latch that announcement across log trimming. Session controls require
    // a ready input driver as well as a network status.
    if (!online && /Webmin ready|Webmin unavailable/.test(board.serial))
        webReady = board.serial.includes("Webmin ready") ? server.address().port : null;
    if (!online && webReady !== undefined && (!room || board.ready)) {
        online = true;
        port.postMessage({ type: "boot", port: webReady });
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

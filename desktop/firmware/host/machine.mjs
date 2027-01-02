import { Worker } from "node:worker_threads";
import { createServer, createConnection } from "node:net";
import { once } from "node:events";
import { subnet } from "./lan.mjs";
import { exchange } from "./usb.mjs";
import { loopback, webPort } from "./isolated.mjs";

// The TCP listener belongs to the lifetime of the emulated device. A reboot
// ends connections but leaves the address and firewall helper in place.
export async function machine(options, report, port = 18443) {
    const { station, room } = options;
    const address = room ? loopback : station.ip;
    const allowed = room ? (ip) => ip === loopback : subnet(station).allowed;
    let board,
        target,
        stopping,
        generation = 0,
        sharing = false;
    const clients = new Set();
    const listener = createServer((socket) => {
        if (
            (room && !Atomics.load(room.wifi, 0)) ||
            !target ||
            !allowed(socket.remoteAddress) ||
            (!sharing && socket.remoteAddress !== address)
        ) {
            socket.destroy();
            return;
        }
        const peer = createConnection(target, "127.0.0.1");
        clients.add(socket);
        const finish = () => {
            clients.delete(socket);
            socket.destroy();
            peer.destroy();
        };
        for (const s of [peer, socket]) {
            s.setNoDelay(true);
            s.on("error", finish);
            s.on("close", finish);
        }
        socket.pipe(peer).pipe(socket);
    });
    listener.listen(room ? webPort : port, address);
    await once(listener, "listening");

    async function stop() {
        target = null;
        for (const s of clients) s.destroy();
        // A watcher reload can race a USB restart. All callers must wait for
        // the same worker to release its protected flash before starting one.
        if (board) {
            stopping = board.terminate();
            board = undefined;
        }
        await stopping;
    }
    return {
        get address() {
            return listener.address();
        },
        disconnect() {
            for (const client of clients) client.destroy();
        },
        enable() {
            if (!room) sharing = true;
        },
        input(event) {
            board?.postMessage(event);
        },
        usb(event) {
            return exchange(board, event);
        },
        async boot(restore, afterStop) {
            const request = ++generation;
            await stop();
            if (request !== generation) return;
            afterStop?.();
            const worker = new Worker(new URL("./board.mjs", import.meta.url), {
                workerData: { ...options, restore },
            });
            board = worker;
            worker.on("message", (data) => {
                if (worker !== board) return;
                if (data.type === "boot") target = data.port;
                report(data);
            });
            worker.on("error", (err) => {
                if (worker !== board) return;
                target = null;
                report({ type: "error", reason: err.message });
            });
        },
        async close() {
            ++generation;
            listener.close();
            await stop();
        },
    };
}

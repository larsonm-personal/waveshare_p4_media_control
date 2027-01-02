// Delay only returning bytes, including TLS. Keep at most one chunk in
// flight per stream and use TCP backpressure for the rest. No packet log.
import { createConnection, createServer } from "node:net";
import { once } from "node:events";

export async function interruption(target, timeline, service, name) {
    const clients = new Set();
    const server = createServer((client) => {
        if (!Atomics.load(service.wifi, 0) || !Atomics.load(service.active, 0) || clients.size >= 16) {
            client.destroy();
            return;
        }
        const peer = createConnection({ ...target, allowHalfOpen: true });
        let cancel;
        function cut() {
            cancel?.();
            clients.delete(cut);
            client.destroy();
            peer.destroy();
        }
        clients.add(cut);
        for (const socket of [client, peer]) {
            socket.setNoDelay(true);
            socket.on("close", cut);
            socket.on("error", cut);
        }
        client.pipe(peer);
        peer.on("end", () => {
            if (!peer.isPaused()) client.end();
        });
        peer.on("data", (chunk) => {
            peer.pause();
            function deliver() {
                if (client.destroyed) return;
                if (service.mode === "silent") return;
                client.write(chunk, () => {
                    if (peer.readableEnded) client.end();
                    else peer.resume();
                });
            }
            if (service.mode === "slow") cancel = timeline.after(service.delay, name + " reply", deliver);
            else deliver();
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return {
        target: { host: "127.0.0.1", port: server.address().port, active: service.active },
        cut() {
            for (const close of clients) close();
        },
        close() {
            this.cut();
            server.close();
        },
    };
}

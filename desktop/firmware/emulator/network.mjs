import { createConnection, createServer } from "node:net";
import { datagramReply } from "./datagram.mjs";
import { once } from "node:events";
import { setImmediate, setTimeout } from "node:timers/promises";
import { createStack } from "../../../third_party/web/network.mjs";

// No protocol parsing, equipment commands, credentials or replay here.
async function relay(connection, socket, streams, key) {
    socket.setNoDelay(true);
    const writer = connection.writable.getWriter();
    const reader = connection.readable.getReader();
    let reset = false;
    // tcpip's raw handle has already been freed once lwIP consumes a
    // reset. Retire both JS pumps before that packet enters the stack.
    function abort() {
        reset = true;
        socket.destroy();
        void reader.cancel().catch(() => {});
        void writer.abort().catch(() => {});
    }
    streams.set(key, abort);
    async function outbound() {
        for (;;) {
            const { value, done } = await reader.read();
            if (done || reset) return;
            if (!socket.write(value)) await once(socket, "drain");
        }
    }
    async function inbound() {
        for await (const bytes of socket) {
            if (reset) return;
            await writer.write(bytes);
        }
    }
    try {
        await Promise.race([outbound(), inbound()]);
    } catch (error) {
        // Refusal, reset or timeout on the real side closes this guest stream.
        if (!reset && !error.code && error.name !== "AbortError") throw error;
    } finally {
        if (streams.get(key) === abort) streams.delete(key);
        socket.destroy();
        if (!reset) await connection.close();
    }
}

// Match rust/app/product/src/device/emulator/cable.rs. UART output arrives in arbitrary
// pieces. Pass ordinary logs through unchanged and send only one short line
// per FIFO credit. The TCP/IP stacks on the two ends handle fragmentation.
function cable(chip, transmit, storage) {
    let attached = false;
    let pending = "";
    let ready = false;
    const lines = [];
    const writer = new WritableStream({ write: transmit }).getWriter();
    function send() {
        if (!ready || !lines.length) return;
        ready = false;
        chip.uart_input(lines.shift());
    }
    return {
        inject(packet) {
            const hex = Buffer.from(packet).toString("hex");
            for (let i = 0; i < hex.length; i += 112) {
                const prefix = i + 112 >= hex.length ? "=" : "+";
                lines.push(Buffer.from(prefix + hex.slice(i, i + 112) + "\n"));
            }
            send();
        },
        reset() {
            if (attached) storage?.restart(chip);
            attached = true;
            pending = "";
            ready = false;
            lines.length = 0;
        },
        receive(stdout) {
            const complete = (pending + stdout).split("\n");
            pending = complete.pop();
            let log = "";
            for (const raw of complete) {
                const line = raw.trimEnd();
                if (line === "IP ready") {
                    ready = true;
                    send();
                } else if (storage && line.startsWith("MEDIA ")) {
                    const [, address, size] = line.split(" ");
                    const ok = storage.transfer(chip, Number(address), Number(size));
                    lines.unshift(Buffer.from(ok ? "!\n" : "?\n"));
                    send();
                } else if (storage && line === "FLASH sync") {
                    storage.sync(chip);
                } else if (line.startsWith("IP ")) {
                    void writer.write(Buffer.from(line.slice(3), "hex"));
                } else log += raw + "\n";
            }
            return log;
        },
    };
}

// A host can map explicit test ports or connect sockets on a single Wi-Fi
// subnet. The virtual TCP stack sees each destination as a local interface.
// All application bytes, including both directions of TLS, stay opaque.
export async function link({
    guest = "192.0.2.2",
    gateway = "192.0.2.1",
    prefix = 24,
    route,
    storage,
    datagram,
}) {
    const stack = await createStack({ initializeLoopback: false });
    const addresses = new Map();
    const listening = new Set();
    const targets = new Map();
    const streams = new Map();
    let opening;
    let cableEnd;

    async function address(host, bits) {
        const tun = await stack.interfaces.createTun({ ip: `${host}/${bits}` });
        void tun.readable.pipeTo(new WritableStream({ write: (packet) => cableEnd.inject(packet) }));
        addresses.set(host, tun.writable.getWriter());
    }
    await address(gateway, prefix);

    async function accept(listener, port) {
        // tcpip 0.4.1 dispatches connections by port even when listen()
        // specifies a host. Two receivers can legitimately use the same
        // port. Use the guest's actual destination for every connection.
        for await (const connection of listener) {
            const attempt = opening;
            if (attempt?.port === port && attempt.target)
                void relay(connection, createConnection(attempt.target), streams, attempt.flow);
            else await connection.close();
        }
    }
    async function packet(data) {
        if (data.length < 28 || data[0] !== 0x45) return;
        if (data[9] === 17 && datagram) {
            const end = cableEnd;
            datagram(
                {
                    host: data.subarray(16, 20).join("."),
                    port: data.readUInt16BE(22),
                    from: data.readUInt16BE(20),
                    data: data.subarray(28),
                },
                (address, port, bytes) => {
                    if (bytes.length <= 1472 && end === cableEnd)
                        end.inject(datagramReply(data, address, port, bytes));
                },
            );
            return;
        }
        if (data.length < 40 || data[9] !== 6) return;
        const host = data.subarray(16, 20).join(".");
        const port = data.readUInt16BE(22);
        const key = `${host}:${port}`;
        // Only a guest-initiated SYN creates an outbound route. Responses
        // to a forwarded connection already have a route via the gateway.
        if ((data[33] & 0x12) === 2) {
            const target = route(host, port);
            if (!target) {
                targets.delete(key);
                return;
            }
            targets.set(key, target);
            if (!addresses.has(host)) await address(host, 32);
            if (!listening.has(port)) {
                const listener = await stack.tcp.listen({ port });
                listening.add(port);
                void accept(listener, port);
            }
        }
        const tun = addresses.get(host);
        if (!tun) return;
        const flow = key + "/" + data.subarray(12, 16).join(".") + ":" + data.readUInt16BE(20);
        const active = streams.get(flow);
        if (data[33] & 4) active?.();
        // The cable serializes packet delivery. The virtual listener and
        // connect() expose no addresses, so associate a new stream with the
        // ACK that completed its handshake. Drain their queued callbacks
        // before processing a second opening packet, even to the same port.
        if (!active && (data[33] & 0x14) === 0x10) {
            opening = { flow, port, target: targets.get(key) };
            try {
                await tun.write(data);
                await setImmediate();
            } finally {
                opening = undefined;
            }
        } else await tun.write(data);
    }

    return {
        attach(chip) {
            cableEnd = cable(chip, packet, storage);
            return cableEnd;
        },
        move(ip) {
            guest = ip;
        },
        forward(port, allowed) {
            return createServer(async (socket) => {
                if (!allowed(socket.remoteAddress)) {
                    socket.destroy();
                    return;
                }
                const fail = () => socket.destroy();
                socket.on("error", fail);
                try {
                    const connection = await stack.tcp.connect({ host: guest, port });
                    if (socket.destroyed || !opening) await connection.close();
                    else await relay(connection, socket, streams, opening.flow);
                } catch {
                    fail();
                }
            });
        },
    };
}

// The peer's TCP timers run in wall time. Schedule against elapsed time,
// not a fresh sleep per slice. A Windows timer can round a 1 ms delay up
// to a scheduler tick. Catch up in short batches and yield to the sockets.
const deadline = new WeakMap();
export async function advanceNetwork(board, fast = false) {
    const now = performance.now();
    const before = board.chip.emulated_us();
    board.advance(5);
    if (fast) {
        deadline.delete(board);
        await setImmediate();
        return;
    }
    const due = Math.max(deadline.get(board) ?? now, now - 80) + (board.chip.emulated_us() - before) / 1000;
    deadline.set(board, due);
    const wait = due - performance.now();
    if (wait >= 1) await setTimeout(Math.floor(wait));
    else await setImmediate();
}

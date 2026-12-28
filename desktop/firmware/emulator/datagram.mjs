import { createSocket } from "node:dgram";

// Match the guest MTU. IPv4 permits an omitted UDP checksum. Only the
// header needs recomputing when the relay puts the packet back on the link.
export function datagramReply(request, address, port, bytes) {
    const frame = Buffer.alloc(28 + bytes.length);
    frame[0] = 0x45;
    frame.writeUInt16BE(frame.length, 2);
    frame[8] = 255;
    frame[9] = 17;
    frame.set(address.split(".").map(Number), 12);
    request.copy(frame, 16, 12, 16);
    let sum = 0;
    for (let i = 0; i < 20; i += 2) sum += frame.readUInt16BE(i);
    while (sum > 65535) sum = (sum & 65535) + (sum >>> 16);
    frame.writeUInt16BE(65535 - sum, 10);
    frame.writeUInt16BE(port, 20);
    frame.writeUInt16BE(request.readUInt16BE(20), 22);
    frame.writeUInt16BE(bytes.length + 8, 24);
    frame.set(bytes, 28);
    return frame;
}

// Only receive while the guest has a discovery query outstanding. Bind the
// multicast listener to the selected adapter and scope every reply to it.
export function multicast(ip, allowed) {
    const sockets = new Map();
    return function send({ host, port, from, data }, reply) {
        const group = host === "224.0.0.251" && port === 5353;
        if (!group && !(host === "239.255.255.250" && port === 1900)) return;
        const id = `${from}:${host}:${port}`;
        let channel = sockets.get(id);
        if (!channel) {
            const socket = createSocket({ type: "udp4", reuseAddr: group });
            channel = { socket, queue: [], timer: null };
            sockets.set(id, channel);
            const close = () => {
                if (!sockets.delete(id)) return;
                clearTimeout(channel.timer);
                socket.close();
            };
            socket.on("error", close);
            socket.on("message", (bytes, remote) => {
                if (remote.address !== ip && allowed(remote.address))
                    reply(remote.address, remote.port, bytes);
            });
            socket.bind(group ? port : 0, group ? "0.0.0.0" : ip, () => {
                try {
                    socket.setMulticastInterface(ip);
                    socket.setMulticastTTL(group ? 255 : 1);
                    socket.setMulticastLoopback(false);
                    if (group) socket.addMembership(host, ip);
                    for (const bytes of channel.queue) socket.send(bytes, port, host);
                    channel.queue = null;
                } catch {
                    close();
                }
            });
            channel.timer = setTimeout(close, 4000);
        }
        channel.timer.refresh();
        if (channel.queue) channel.queue.push(data);
        else channel.socket.send(data, port, host);
    };
}

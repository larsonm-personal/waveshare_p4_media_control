// Status-only Cast v2. Close unsupported streams without taking down the room.
import { once } from "node:events";
import { createServer } from "node:tls";
function packet(source, topic, body) {
    const field = (id, text) => {
        const bytes = Buffer.from(text);
        if (bytes.length >= 16384) throw Error("Cast field too large");
        const size = bytes.length < 128 ? [bytes.length] : [(bytes.length & 127) | 128, bytes.length >> 7];
        return Buffer.concat([Buffer.of((id << 3) + 2, ...size), bytes]);
    };
    const contents = Buffer.concat([
        Buffer.of(8, 0),
        field(2, source),
        field(3, "sender-0"),
        field(4, topic),
        Buffer.of(40, 0),
        field(6, JSON.stringify(body)),
    ]);
    const length = Buffer.alloc(4);
    length.writeUInt32BE(contents.length);
    return Buffer.concat([length, contents]);
}
export async function castReceiver(tls, observe) {
    const calls = [];
    const control = {
        silent: false,
        activeInput: true,
        standby: false,
        session: "private-first-session",
        mediaRequests: 0,
        receiverRequests: 0,
        withheld: 0,
        state: "PAUSED",
        position: 42.125,
        duration: 125,
        live: false,
    };
    const root = "urn:x-cast:com.google.cast.";
    const media = root + "media";
    const server = createServer(tls, (socket) => {
        socket.on("error", () => {});
        let buffer = Buffer.alloc(0);
        socket.on("data", (bytes) => {
            try {
                receive(bytes);
            } catch {
                socket.destroy();
            }
        });
        function receive(bytes) {
            buffer = Buffer.concat([buffer, bytes]);
            if (buffer.length > 65536) throw Error("Cast frame too large");
            while (buffer.length >= 4 && buffer.length >= 4 + buffer.readUInt32BE(0)) {
                const end = 4 + buffer.readUInt32BE(0);
                const frame = buffer.subarray(4, end);
                buffer = buffer.subarray(end);
                let i = 0;
                const byte = (n) => {
                    if (frame[i++] !== n) throw Error("Unexpected Cast tag");
                };
                const string = (tag) => {
                    byte(tag);
                    const length = frame[i++];
                    if (!(length < 128) || i + length > frame.length) throw Error("Invalid Cast length");
                    i += length;
                    return frame.subarray(i - length, i).toString();
                };
                byte(8);
                byte(0);
                if (string(18) !== "sender-0") throw Error("Unexpected Cast message");
                const target = string(26),
                    topic = string(34);
                byte(40);
                byte(0);
                const { type, requestId } = JSON.parse(string(50));
                if (!observe) calls.push(type);
                if (topic === root + "tp.connection") {
                    if (type !== "CONNECT") throw Error("Unexpected Cast message");
                    continue;
                }
                if (topic === root + "tp.heartbeat") {
                    if (type !== "PONG") throw Error("Unexpected Cast message");
                    continue;
                }
                if (type !== "GET_STATUS") throw Error("Unexpected Cast message");
                observe?.(target === "receiver-0" ? "receiver" : "media");
                if (control.silent) {
                    control.withheld++;
                    continue;
                }
                if (target === "receiver-0") {
                    if (topic !== root + "receiver") throw Error("Unexpected Cast message");
                    control.receiverRequests++;
                    socket.write(packet(target, root + "tp.heartbeat", { type: "PING" }));
                    socket.write(
                        packet(target, topic, {
                            type: "RECEIVER_STATUS",
                            requestId,
                            status: {
                                isActiveInput: control.activeInput,
                                isStandBy: control.standby,
                                applications: [
                                    {
                                        sessionId: control.session,
                                        transportId: "active",
                                        namespaces: [{ name: media }],
                                    },
                                ],
                            },
                        }),
                    );
                } else {
                    if (target !== "active") throw Error("Unexpected Cast message");
                    if (topic !== media) throw Error("Unexpected Cast message");
                    const reply = packet(target, topic, {
                        type: "MEDIA_STATUS",
                        requestId,
                        status: [
                            {
                                mediaSessionId: 9,
                                playerState: control.state,
                                currentTime: control.position,
                                activeTrackIds: control.selection,
                                media: {
                                    duration: control.duration,
                                    tracks: control.tracks,
                                    streamType: control.live ? "LIVE" : "BUFFERED",
                                    contentId: "not-for-display",
                                    contentType: 'video/mp4; codecs="avc1, mp4a"',
                                    metadata: { title: "not-for-display" },
                                },
                            },
                        ],
                    });
                    control.mediaRequests++;
                    if (control.replaceDuringReply) {
                        control.replaceDuringReply = false;
                        control.session = "private-replacement-session";
                        control.position = 42.125;
                    }
                    socket.write(reply.subarray(0, 3));
                    socket.write(reply.subarray(3));
                }
            }
        }
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { calls, control, server, target: { host: "127.0.0.1", port: server.address().port } };
}

// A status-only Cast v2 receiver. Any other request fails the test.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:tls";
function packet(source, topic, body) {
    const field = (id, text) => {
        const bytes = Buffer.from(text);
        assert.ok(bytes.length < 16384);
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
export async function castReceiver(tls) {
    const calls = [];
    const control = {
        silent: false,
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
            buffer = Buffer.concat([buffer, bytes]);
            while (buffer.length >= 4 && buffer.length >= 4 + buffer.readUInt32BE(0)) {
                const end = 4 + buffer.readUInt32BE(0);
                const frame = buffer.subarray(4, end);
                buffer = buffer.subarray(end);
                let i = 0;
                const byte = (n) => assert.equal(frame[i++], n);
                const string = (tag) => {
                    byte(tag);
                    const length = frame[i++];
                    assert.ok(length < 128);
                    i += length;
                    return frame.subarray(i - length, i).toString();
                };
                byte(8);
                byte(0);
                assert.equal(string(18), "sender-0");
                const target = string(26),
                    topic = string(34);
                byte(40);
                byte(0);
                const { type, requestId } = JSON.parse(string(50));
                calls.push(type);
                if (topic === root + "tp.connection") {
                    assert.equal(type, "CONNECT");
                    continue;
                }
                if (topic === root + "tp.heartbeat") {
                    assert.equal(type, "PONG");
                    continue;
                }
                assert.equal(type, "GET_STATUS");
                if (control.silent) {
                    control.withheld++;
                    continue;
                }
                if (target === "receiver-0") {
                    assert.equal(topic, root + "receiver");
                    control.receiverRequests++;
                    socket.write(packet(target, root + "tp.heartbeat", { type: "PING" }));
                    socket.write(
                        packet(target, topic, {
                            type: "RECEIVER_STATUS",
                            requestId,
                            status: {
                                isActiveInput: true,
                                isStandBy: false,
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
                    assert.equal(target, "active");
                    assert.equal(topic, media);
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
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { calls, control, server, target: { host: "127.0.0.1", port: server.address().port } };
}

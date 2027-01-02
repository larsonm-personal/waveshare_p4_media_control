// The two Android TV TLS services share the paired client's certificate.
// No client is authorized until it answers the current on-screen challenge.
import { createHash, randomBytes, timingSafeEqual, X509Certificate } from "node:crypto";
import { once } from "node:events";
import { createServer } from "node:tls";

function publicNumbers(raw) {
    const rsa = new X509Certificate(raw).publicKey.export({ format: "jwk" });
    return Buffer.concat([Buffer.from(rsa.n, "base64url"), Buffer.from(rsa.e, "base64url")]);
}
const hex = (text) => Buffer.from(text, "hex");

async function endpoint(identity, connected) {
    const server = createServer({ ...identity, requestCert: true, rejectUnauthorized: false }, (socket) => {
        socket.on("error", () => {});
        const client = socket.getPeerCertificate();
        if (!client?.raw || !client.modulus) {
            socket.destroy();
            return;
        }
        const write = (bytes) => socket.write(Buffer.concat([Buffer.of(bytes.length), bytes]));
        const handle = connected(socket, client, write);
        if (!handle) {
            socket.destroy();
            return;
        }
        let queued = Buffer.alloc(0);
        socket.on("data", (data) => {
            queued = Buffer.concat([queued, data]);
            // Frames used by the remote and pairing messages are short.
            while (queued.length && queued.length > queued[0]) {
                const len = queued[0] + 1;
                if (len === 1 || handle(queued.subarray(1, len)) === false) {
                    socket.destroy();
                    return;
                }
                queued = queued.subarray(len);
            }
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { server, target: { host: "127.0.0.1", port: server.address().port } };
}

export async function shield(identity, { observe, onKey, onEdit, approved } = {}) {
    let pending, active;
    let lastNonce = Buffer.alloc(0);
    const state = { pings: 0, sessions: 0, original: true, on: true, keys: true, app: "org.app" };
    const pairing = await endpoint(identity, (socket, peer, write) => {
        let step = 0;
        let nonce;
        do {
            nonce = randomBytes(2);
        } while (nonce.equals(lastNonce));
        lastNonce = nonce;
        const proof = createHash("sha256")
            .update(publicNumbers(peer.raw))
            .update(publicNumbers(socket.getCertificate().raw))
            .update(nonce)
            .digest();
        socket.once("close", () => {
            if (pending?.socket === socket) pending = undefined;
        });
        return (frame) => {
            if (!frame.subarray(0, 5).equals(hex("080210c801"))) return false;
            const ok = (field) => write(hex("080210c801" + field));
            switch (step++) {
                case 0:
                    if (!frame.includes("Media Puck")) return false;
                    ok("5a00");
                    break;
                case 1:
                    if (!frame.subarray(5).equals(hex("a201080a04080310061801"))) return false;
                    ok("a20106120408031006");
                    break;
                case 2:
                    if (!frame.subarray(5).equals(hex("f201080a04080310061001"))) return false;
                    pending?.socket.destroy();
                    pending = { socket, code: Buffer.concat([proof.subarray(0, 1), nonce]).toString("hex") };
                    observe?.("prompt");
                    ok("fa0100");
                    break;
                case 3:
                    if (
                        pending?.socket !== socket ||
                        frame.length < 37 ||
                        !timingSafeEqual(frame.subarray(-32), proof)
                    ) {
                        observe?.("reject");
                        return false;
                    }
                    pending = undefined;
                    approved = peer.fingerprint256;
                    observe?.("approve");
                    ok("ca0200");
                    break;
                default:
                    return false;
            }
            return true;
        };
    });
    function changeApp(original = false) {
        state.app = original ? "org.app" : "org.new";
        if (!active || active.socket.destroyed) return;
        active.write(hex(original ? "a2010b0a0962076f72672e617070" : "a2010b0a0962076f72672e6e6577"));
    }
    const ping = hex("42020823");
    function heartbeat() {
        if (!active?.ready || active.socket.destroyed) return;
        active.write(ping);
    }
    async function startRemote() {
        return endpoint(identity, (socket, peer, write) => {
            if (!approved || approved !== peer.fingerprint256) return null;
            active = { socket, write };
            state.sessions++;
            observe?.("resume");
            // Power, app and heartbeat remain available without key injection.
            write(hex(state.keys ? "0a0c082712080a06536869656c64" : "0a0c082512080a06536869656c64"));
            return (frame) => {
                if (frame[0] === 10) write(hex("12020827"));
                else if (frame[0] === 18) {
                    write(hex(state.on ? "c202020801" : "c202020800"));
                    changeApp(state.original);
                    if (active?.socket === socket) active.ready = true;
                    write(ping);
                } else if (frame[0] === 74) {
                    if (!frame.equals(hex("4a020823"))) return false;
                    state.pings++;
                    observe?.("heartbeat");
                } else if (frame[0] === 0xaa && frame[1] === 1) {
                    observe?.("edit");
                    onEdit?.(frame);
                } else {
                    observe?.("key");
                    onKey?.(frame);
                }
                return true;
            };
        });
    }
    const remote = await startRemote().catch((error) => {
        pairing.server.close();
        throw error;
    });
    return {
        pairing,
        remote,
        state,
        changeApp,
        heartbeat,
        forget() {
            approved = pending = active = undefined;
        },
        reportPower(on) {
            state.on = on;
            if (active && !active.socket.destroyed) active.write(hex(on ? "c202020801" : "c202020800"));
        },
        get code() {
            return pending?.code;
        },
        get approval() {
            return approved;
        },
        get paired() {
            return Boolean(approved);
        },
        focus(field) {
            active.write(Buffer.concat([hex("a201110a0b082562076f72672e617070120208"), Buffer.of(field)]));
        },
        splitApp() {
            const { socket } = active;
            const packet = hex("0ea2010b0a0962076f72672e6e6577");
            socket.write(packet.subarray(0, 9));
            return () => {
                state.app = "org.new";
                socket.write(packet.subarray(9));
            };
        },
    };
}

import assert from "node:assert/strict";
import { createServer } from "node:https";
import { once } from "node:events";
import { WebSocketServer } from "../../third_party/web/network.mjs";

// The TV lives outside ESP-EMU. At this boundary we only see real TLS,
// WebSocket frames, SSAP and LG's second, long-lived input socket.
export async function television(identity, host = "192.0.2.20") {
    const https = createServer(identity);
    const server = new WebSocketServer({ server: https });
    const log = { approvals: 0, resumptions: 0, keys: [], inputs: 0, controls: 0, errors: [], requests: [] };
    let reject = false,
        hold = false,
        approve,
        control,
        input;
    let appId = "com.webos.app.hdmi1";
    https.on("tlsClientError", (e) => log.errors.push(e.code));
    server.on("connection", (socket, req) => {
        socket.on("error", () => {});
        if (req.url === "/input/fixture") {
            ++log.inputs;
            input = socket;
            socket.on("message", (frame) => {
                log.trace?.("key");
                log.keys.push(frame.toString());
            });
            return;
        }
        assert.equal(req.url, "/");
        control = socket;
        ++log.controls;
        socket.on("message", (frame) => {
            const { type, id, payload, uri } = JSON.parse(frame.toString());
            const send = (type, data, ref = id) =>
                socket.send(JSON.stringify({ type, id: ref, payload: data }));
            if (type === "hello") {
                assert.equal(payload.appName, "Media Puck");
                send("hello", {});
                return;
            }
            if (type === "register") {
                if (payload["client-key"]) {
                    assert.equal(payload["client-key"], "fixture-key");
                    if (reject) return send("error", {});
                    log.resumptions++;
                } else {
                    log.approvals++;
                    send("response", { pairingType: "PROMPT" });
                    if (hold) {
                        approve = () => {
                            if (socket.readyState === socket.OPEN)
                                send("registered", { "client-key": "fixture-key" });
                        };
                        return;
                    }
                }
                send("registered", { "client-key": "fixture-key" });
                return;
            }
            log.requests.push(uri);
            if (uri.endsWith("getPointerInputSocket"))
                send("response", { socketPath: `wss://${host}:3001/input/fixture` });
            else if (uri.endsWith("getPowerState")) send("response", { state: "Active" });
            else if (uri.endsWith("getForegroundAppInfo")) send("response", { appId });
            else if (uri.endsWith("getExternalInputList"))
                send("response", {
                    devices: [1, 2].map((n) => ({
                        id: "HDMI_" + n,
                        label: "HDMI " + n,
                        appId: "com.webos.app.hdmi" + n,
                    })),
                });
            else if (uri.endsWith("getSystemInfo"))
                send("response", { modelName: "Test TV", padding: "z".repeat(3000) });
            else if (uri.endsWith("getSoundOutput")) send("response", { soundOutput: "external_arc" });
            else if (uri.endsWith("switchInput")) {
                appId = "com.webos.app.hdmi" + payload.inputId.slice(-1);
                send("response", { returnValue: true });
                send("response", { appId }, "foreground");
            } else if (uri.endsWith("getSystemSettings"))
                send("response", { settings: { [payload.keys[0]]: "auto" } });
            else send("error", {});
        });
    });
    https.listen(0, "127.0.0.1");
    await once(https, "listening");
    return {
        log,
        server: https,
        target: { host: "127.0.0.1", port: https.address().port },
        rejectKey(on) {
            reject = on;
        },
        holdApproval(on) {
            hold = on;
            if (!on) {
                approve?.();
                approve = null;
            }
        },
        pause() {
            for (const socket of server.clients) socket.pause();
            return server.clients.size;
        },
        pauseChannel(channel) {
            const socket = channel === "control" ? control : input;
            socket.pause();
            return () => {
                if (socket.readyState === socket.OPEN) socket.resume();
            };
        },
        dropInput() {
            input.terminate();
        },
        close() {
            for (const s of server.clients) s.terminate();
            server.close();
            https.close();
        },
    };
}

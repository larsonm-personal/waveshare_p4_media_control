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
        decline = false,
        hold = false,
        approve,
        paused,
        input;
    const frozen = new Set();
    function suspend(socket, channel) {
        if (paused !== "both" && paused !== channel) return;
        socket.pause();
        frozen.add(socket);
        socket.once("close", () => frozen.delete(socket));
    }
    let appId = "com.webos.app.hdmi1";
    let power = "Active";
    https.on("tlsClientError", (e) => log.errors.push(e.code));
    server.on("connection", (socket, req) => {
        socket.on("error", () => {});
        socket.channel = req.url === "/" ? "control" : "input";
        suspend(socket, socket.channel);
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
        ++log.controls;
        log.controlOpen?.();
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
                    if (reject) {
                        send("error", {});
                        return;
                    }
                    log.resumptions++;
                } else {
                    log.approvals++;
                    send("response", { pairingType: "PROMPT" });
                    if (decline) {
                        send("error", {});
                        return;
                    }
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
            if (uri.endsWith("getPointerInputSocket")) {
                log.inputRequest?.();
                send("response", { socketPath: `wss://${host}:3001/input/fixture` });
            } else if (uri.endsWith("getPowerState")) send("response", { state: power });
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
            } else if (uri.endsWith("getSystemSettings")) {
                const key = payload.keys[0];
                if (log.setting) log.setting(key, send);
                else send("response", { settings: { [key]: "auto" } });
            } else send("error", {});
        });
    });
    https.listen(0, "127.0.0.1");
    await once(https, "listening");
    return {
        log,
        server: https,
        target: { host: "127.0.0.1", port: https.address().port },
        denyApproval(on) {
            decline = on;
        },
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
        pauseChannel(channel) {
            assert.equal(paused, undefined);
            paused = channel;
            for (const socket of server.clients) suspend(socket, socket.channel);
            assert.ok(frozen.size >= (channel === "both" ? 2 : 1), "expected a connected channel");
            return () => {
                paused = undefined;
                for (const socket of frozen) {
                    if (socket.readyState === socket.OPEN) socket.resume();
                }
                frozen.clear();
            };
        },
        splitSource(id) {
            const socket = [...server.clients].find(
                (s) => s.channel === "control" && s.readyState === s.OPEN,
            );
            assert.ok(socket);
            const text = JSON.stringify({ type: "response", id: "foreground", payload: { appId: id } });
            const split = text.indexOf(id);
            socket.send(text.slice(0, split), { fin: false });
            return () => {
                appId = id;
                socket.send(text.slice(split), { fin: true });
            };
        },
        reportPower(on) {
            power = on ? "Active" : "Standby";
            for (const socket of server.clients) {
                if (socket.channel === "control" && socket.readyState === socket.OPEN) {
                    socket.send(JSON.stringify({ type: "response", id: "power", payload: { state: power } }));
                }
            }
        },
        dropControl() {
            const socket = [...server.clients].find(
                (s) => s.channel === "control" && s.readyState === s.OPEN,
            );
            assert.ok(socket);
            socket.terminate();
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

import { createServer } from "node:https";
import { once } from "node:events";
import { WebSocketServer } from "../../third_party/web/network.mjs";

// The TV lives outside ESP-EMU. At this boundary we only see real TLS,
// WebSocket frames, SSAP and LG's second, long-lived input socket.
export async function television(
    identity,
    host = "192.0.2.20",
    { observe, key = "fixture-key", manual = false } = {},
) {
    const https = createServer(identity);
    const server = new WebSocketServer({ server: https });
    const log = { approvals: 0, resumptions: 0, keys: [], inputs: 0, controls: 0, errors: [], requests: [] };
    let reject = false,
        decline = false,
        hold = manual,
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
    https.on("tlsClientError", (e) => {
        if (!observe) log.errors.push(e.code);
    });
    server.on("connection", (socket, req) => {
        socket.on("error", () => {});
        socket.channel = req.url === "/" ? "control" : "input";
        suspend(socket, socket.channel);
        if (req.url === "/input/fixture") {
            ++log.inputs;
            input = socket;
            socket.on("message", (frame) => {
                log.trace?.("key");
                observe?.("key");
                if (!observe) log.keys.push(frame.toString());
            });
            return;
        }
        if (req.url !== "/") {
            socket.terminate();
            return;
        }
        let registered = false;
        ++log.controls;
        log.controlOpen?.();
        socket.on("message", (frame) => {
            let message;
            try {
                message = JSON.parse(frame.toString());
            } catch {
                socket.terminate();
                return;
            }
            const { type, id, payload, uri } = message ?? {};
            const send = (type, data, ref = id) =>
                socket.send(JSON.stringify({ type, id: ref, payload: data }));
            if (type === "hello") {
                if (payload?.appName !== "Media Puck") {
                    socket.terminate();
                    return;
                }
                send("hello", {});
                return;
            }
            function accept() {
                registered = true;
                send("registered", { "client-key": key });
            }
            if (type === "register" && payload) {
                if (payload["client-key"]) {
                    if (reject || payload["client-key"] !== key) {
                        send("error", {});
                        return;
                    }
                    log.resumptions++;
                    observe?.("resume");
                } else {
                    log.approvals++;
                    observe?.("prompt");
                    send("response", { pairingType: "PROMPT" });
                    if (decline) {
                        send("error", {});
                        return;
                    }
                    if (hold) {
                        const pending = (accepted) => {
                            if (socket.readyState !== socket.OPEN) return;
                            observe?.(accepted ? "approve" : "decline");
                            if (accepted) accept();
                            else send("error", {});
                        };
                        approve = pending;
                        socket.once("close", () => {
                            if (approve === pending) approve = undefined;
                        });
                        return;
                    }
                }
                accept();
                return;
            }
            if (!registered || typeof uri !== "string") {
                send("error", {});
                return;
            }
            if (!uri.endsWith("switchInput") && !uri.endsWith("turnOff")) observe?.("read");
            if (!observe) log.requests.push(uri);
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
            else if (uri.endsWith("turnOff")) {
                power = "Standby";
                observe?.("control", "puck", "tv");
                send("response", { returnValue: true });
                send("response", { state: power }, "power");
            } else if (uri.endsWith("switchInput") && /^HDMI_[12]$/.test(payload?.inputId)) {
                if (log.switchInput) {
                    log.switchInput(payload.inputId, send, id);
                    return;
                }
                appId = "com.webos.app.hdmi" + payload.inputId.slice(-1);
                observe?.("control", "puck", "app");
                send("response", { returnValue: true });
                send("response", { appId }, "foreground");
            } else if (uri.endsWith("getSystemSettings") && Array.isArray(payload?.keys)) {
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
        move(address) {
            host = address;
        },
        replaceKey(next) {
            key = next;
            approve = undefined;
        },
        get pending() {
            return Boolean(approve);
        },
        get state() {
            return { power, appId, resumptions: log.resumptions };
        },
        respond(accepted) {
            const pending = approve;
            approve = undefined;
            pending?.(accepted);
        },
        denyApproval(on) {
            decline = on;
        },
        rejectKey(on) {
            reject = on;
        },
        holdApproval(on) {
            hold = on;
            if (!on) {
                approve?.(true);
                approve = null;
            }
        },
        pauseChannel(channel) {
            if (paused) throw Error("Channel already paused");
            paused = channel;
            for (const socket of server.clients) suspend(socket, socket.channel);
            if (!frozen.size) throw Error("No connected channel");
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
            if (!socket) throw Error("No TV control socket");
            const text = JSON.stringify({ type: "response", id: "foreground", payload: { appId: id } });
            const split = text.indexOf(id);
            socket.send(text.slice(0, split), { fin: false });
            return () => {
                appId = id;
                socket.send(text.slice(split), { fin: true });
            };
        },
        reportInputs(devices) {
            for (const socket of server.clients) {
                if (socket.channel === "control" && socket.readyState === socket.OPEN)
                    socket.send(JSON.stringify({ type: "response", id: "inputs", payload: { devices } }));
            }
        },
        reportApp(id) {
            appId = id;
            for (const socket of server.clients) {
                if (socket.channel === "control" && socket.readyState === socket.OPEN)
                    socket.send(JSON.stringify({ type: "response", id: "foreground", payload: { appId } }));
            }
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
            if (!socket) throw Error("No TV control socket");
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

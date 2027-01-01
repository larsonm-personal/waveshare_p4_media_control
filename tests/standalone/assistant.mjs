import { createServer } from "node:http";
import { createServer as createSecureServer } from "node:https";
import { once } from "node:events";
import { readBody } from "./body.mjs";

export const token = "fixture-HA-token";
export async function assistant(tls) {
    const devices = {
        "switch.first": "off",
        "switch.second": "on",
        "light.lamp": "off",
        "scene.movie": "unknown",
        "sensor.private": "private-state",
        "infrared.wardrobe": "on",
        "infrared.sensor": "on",
        "remote.hall": "unavailable",
    };
    const control = { attempts: 0, incompleteBodies: 0, expected: token };
    const traffic = [];
    const writes = [],
        reads = [];
    async function respond(req, res) {
        // Count rejected and unauthorized attempts too, without logging headers.
        ++control.attempts;
        if (req.headers.authorization !== "Bearer " + control.expected) {
            res.writeHead(401);
            return res.end();
        }
        if (req.method === "POST") control.trace?.("headers");
        const body = await readBody(req);
        if (body === undefined) {
            ++control.incompleteBodies;
            return undefined;
        }
        function state(entity_id) {
            return {
                entity_id,
                state: devices[entity_id],
                attributes: {
                    friendly_name: "Living room " + entity_id,
                    device_class: entity_id === "infrared.wardrobe" ? "emitter" : "receiver",
                },
            };
        }
        const json = (data) => res.end(JSON.stringify(data));
        const path = req.url;
        if (req.method === "GET") {
            reads.push(path);
            if (path === "/api/states") {
                if (control.discoveryStatus) {
                    res.writeHead(control.discoveryStatus);
                    return res.end();
                }
                if (control.holdDiscovery) {
                    delete control.holdDiscovery;
                    await new Promise((resolve) => {
                        control.resumeDiscovery = resolve;
                    });
                    delete control.resumeDiscovery;
                }
                return json(Object.keys(devices).map(state));
            }
            const id = path.slice("/api/states/".length);
            if (path.startsWith("/api/states/") && id in devices) {
                if (id === "light.lamp") control.trace?.("read");
                traffic.push("read " + id);
                const failure = control.failedRead;
                if (id === failure?.id || failure?.id === "*") {
                    ++failure.count;
                    if (failure.silent) return undefined;
                    res.writeHead(failure.status);
                    return res.end(failure.body);
                }
                if (id === control.holdRead) {
                    delete control.holdRead;
                    await new Promise((resolve) => {
                        control.resume = resolve;
                    });
                }
                if (control.closeRead === id) {
                    delete control.closeRead;
                    res.setHeader("Connection", "close");
                }
                return json(state(id));
            }
        } else if (req.method === "POST" && path.startsWith("/api/services/")) {
            control.trace?.("body");
            const data = JSON.parse(body);
            if (path.includes("/list_commands?"))
                return json({
                    changed_states: [state("sensor.private")],
                    service_response: {
                        entity_id: data.entity_id,
                        ha_version: "2026.12",
                        unavailable: false,
                        devices: { LG: ["Up", "Down"] },
                    },
                });
            traffic.push("write " + data.entity_id);
            writes.push({ path, data });
            if (control.refuseWrite) {
                const { status } = control.refuseWrite;
                control.refuseWrite.attempts = control.attempts;
                res.writeHead(status);
                return res.end();
            }
            if (control.hold)
                await new Promise((resolve) => {
                    control.release = resolve;
                    control.trace?.("held");
                });
            if (path.endsWith("/turn_on")) devices[data.entity_id] = "on";
            if (path.endsWith("/turn_off")) devices[data.entity_id] = "off";
            if (data.entity_id === control.loseReply) {
                delete control.loseReply;
                control.trace?.("drop");
                return res.destroy();
            }
            control.trace?.("ack");
            return json([]);
        }
        res.writeHead(404);
        return res.end();
    }
    const server = tls ? createSecureServer(tls, respond) : createServer(respond);
    server.keepAliveTimeout = 60000;
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return {
        control,
        server,
        writes,
        reads,
        devices,
        traffic,
        target: { host: "127.0.0.1", port: server.address().port },
    };
}

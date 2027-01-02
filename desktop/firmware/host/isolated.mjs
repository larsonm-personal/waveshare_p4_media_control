// A closed, in-process LAN. Never use Wi-Fi, host DNS, multicast sockets
// or guest-selected host ports. The registry comes from local fixture owners.
import { replyPacket } from "./mdns.mjs";
import { isIPv4 } from "node:net";
import { resolver } from "../emulator/resolver.mjs";

export const loopback = "127.0.0.1";
export const webPort = 18445;
export const lease = Object.freeze({
    ip: "192.0.2.2",
    gateway: "192.0.2.1",
    prefix: 24,
    ssid: "Virtual room",
    bars: 4,
    virtual_room: true,
});

const mdns = new Map([
    ["shield", ["_androidtvremote2", "Shield", 6466]],
    ["assistant", ["_home-assistant", "House", 8123]],
]);
const services = new Map([
    ["denon", "urn:schemas-denon-com:device:AiosDevice:1"],
    ["tv", "urn:lge-com:service:webos-second-screen:1"],
]);

const validPort = (port) => Number.isInteger(port) && port > 0 && port <= 65535;
export function isolated(peers, wifi) {
    // A changed lease moves the whole physical box (e.g. Denon and HEOS).
    // Rebuild DNS, discovery and TCP routes from the same address generation.
    let current, version;
    function network() {
        const flags = peers.map((peer) => (peer.moved ? Atomics.load(peer.moved, 0) : 0));
        const key = flags.join(",");
        if (version !== key) {
            current = registry(peers.map((peer, i) => (flags[i] ? { ...peer, ip: peer.alternate } : peer)));
            version = key;
        }
        return current;
    }
    network();
    const up = () => !wifi || Atomics.load(wifi, 0);
    return {
        route: (host, port) => (up() ? network().route(host, port) : null),
        async datagram(request, reply) {
            if (up()) await network().datagram(request, reply);
        },
    };
}
function registry(peers) {
    const names = new Map(),
        routes = new Map(),
        discovery = [];
    for (const { ip, name, ports, service } of peers) {
        if (
            !isIPv4(ip) ||
            !ip.startsWith("192.0.2.") ||
            Number(ip.split(".")[3]) < 3 ||
            ip.endsWith(".255") ||
            !/^[a-z][a-z0-9-]{0,61}\.test$/.test(name) ||
            names.has(name) ||
            routes.has(ip)
        )
            throw Error("Expected a unique synthetic room address and .test name.");
        const endpoints = new Map();
        for (const [port, target] of ports) {
            if (
                !validPort(port) ||
                endpoints.has(port) ||
                target.host !== loopback ||
                !validPort(target.port)
            )
                throw Error("Expected an explicit loopback peer port.");
            // Copy only numeric TCP destinations. Never pass through a socket
            // path, custom lookup function or another net.connect option.
            const destination = Object.freeze({ host: loopback, port: target.port });
            const { active } = target;
            endpoints.set(port, () => (!active || Atomics.load(active, 0) ? destination : null));
        }
        if (!endpoints.size) throw Error("Missing room peer endpoint.");
        routes.set(ip, endpoints);
        names.set(name, ip);
        if (mdns.has(service)) {
            const [kind, title, port] = mdns.get(service);
            if (!endpoints.has(port)) throw Error("Missing advertised port.");
            discovery.push({
                ip,
                kind,
                available: endpoints.get(port),
                packet: replyPacket(kind, title, port, ip, "http://" + ip + ":" + port),
            });
        } else if (service) {
            if (!services.has(service)) throw Error("Unknown discovery service.");
            const available = endpoints.get(service === "tv" ? 3001 : 8080);
            if (!available) throw Error("Missing advertised port.");
            discovery.push({ ip, target: services.get(service), available });
        }
    }
    const resolve = resolver(
        lease.gateway,
        (ip) => routes.has(ip),
        async (name) => {
            const address = names.get(name.toLowerCase());
            if (!address) throw Object.assign(Error("No synthetic record"), { code: "ENOTFOUND" });
            return [{ address }];
        },
    );
    return {
        route(host, port) {
            return routes.get(host)?.get(port)?.() ?? null;
        },
        async datagram(request, reply) {
            const { host, port, data } = request;
            if (host === lease.gateway && port === 53) {
                await resolve(request, reply);
                return;
            }
            // The boot block already supplies the local clock to ESP-IDF.
            // No discovery traffic is reflected, even to a loopback socket.
            if (data.length > 1472) return;
            if (host === "224.0.0.251" && port === 5353) {
                for (const { ip, kind, packet, available } of discovery) {
                    if (kind && available() && data.includes(kind)) reply(ip, port, packet);
                }
                return;
            }
            if (host !== "239.255.255.250" || port !== 1900) return;
            const lines = data.toString("ascii").split("\r\n");
            if (lines[0] !== "M-SEARCH * HTTP/1.1") return;
            for (const { ip, target, available } of discovery) {
                if (target && available() && lines.includes("ST: " + target))
                    reply(ip, 1900, Buffer.from("HTTP/1.1 200 OK\r\nST: " + target + "\r\n\r\n"));
            }
        },
    };
}

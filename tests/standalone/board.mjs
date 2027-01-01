import { setTimeout as delay } from "node:timers/promises";
import assert from "node:assert/strict";
import { request } from "node:https";
import { once } from "node:events";
import { gunzipSync } from "node:zlib";
import { openPuck } from "../../desktop/firmware/emulator/open.mjs";
import { storage } from "../../desktop/firmware/emulator/storage.mjs";
import { link, advanceNetwork } from "../../desktop/firmware/emulator/network.mjs";

// The virtual source supplies fixed random bytes only in this test.
// The firmware generates and persists the login exactly as on a new dial.
export const password = "ABCDEFGHJKLMNPQRSTUV";
const entropy = Buffer.from(Array.from({ length: 20 }, (_, i) => i));
const defaultStation = { ip: "192.0.2.2", gateway: "192.0.2.1", prefix: 24, ssid: "Puck fixture", bars: 4 };

// All sockets end at loopback fixtures. ESP-IDF terminates incoming TLS
// and owns the session. The runner receives the same bytes as a browser.
export async function openRoom(
    folder,
    image,
    { saved, route = () => null, datagram, drive = new Map(), random = entropy, acceptWrite, lease } = {},
) {
    const station = { ...defaultStation, ...lease };
    let host = station.ip + ":18443";
    let flash = saved;
    const media = storage({
        station,
        entropy: random,
        drive,
        saved,
        write(changes) {
            if (acceptWrite && !acceptWrite(changes)) return false;
            for (const [name, bytes] of changes) drive.set(name, bytes);
            return true;
        },
        save(s) {
            flash = s;
        },
    });
    const adapter = await link({
        guest: station.ip,
        gateway: station.gateway,
        prefix: station.prefix,
        route,
        datagram,
        storage: media,
    });
    let cable;
    const { chip, board } = await openPuck(folder, image, {
        peer(chip) {
            cable = adapter.attach(chip);
            return cable;
        },
        prepare: media.prepare,
    });
    const server = adapter.forward(18443, (ip) => ip === "127.0.0.1");
    let connections = 0;
    server.on("connection", (socket) => {
        ++connections;
        socket.once("close", () => --connections);
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    let fingerprint;
    const main = { cookie: "" };
    const loopControl = new AbortController();
    const loop = (async () => {
        while (!loopControl.signal.aborted) {
            try {
                await advanceNetwork(board);
            } catch (error) {
                console.error(board.serial.slice(-7000));
                throw error;
            }
            if (/Guru Meditation|abort\(\)|Task watchdog|Room startup failed|panic'ed/.test(board.serial))
                throw Error("Firmware fault: " + board.serial.slice(-1000));
        }
    })();

    async function until(condition, label, limit = 12000) {
        const end = chip.emulated_us() + limit * 1000;
        while (!condition()) {
            if (chip.emulated_us() > end) throw Error("Timeout: " + label + " " + board.serial.slice(-800));
            await delay(8);
        }
    }
    function http(path, body, extra = {}, client = main, sendBody) {
        const headers = {
            Host: host,
            Origin: "https://" + host,
            "X-Puck": "1",
            Cookie: client.cookie,
            ...extra,
        };
        const binary = Buffer.isBuffer(body);
        const data = binary ? body : body ? Buffer.from(JSON.stringify(body)) : null;
        if (data)
            Object.assign(headers, {
                "content-type": binary ? "application/octet-stream" : "application/json",
                // A transfer test can stop before its advertised length.
                "content-length": extra["content-length"] ?? data.length,
            });
        const hostStart = Date.now();
        const guestStart = chip.emulated_us();
        return new Promise((resolve, reject) => {
            let secureAt;
            const req = request(
                {
                    host: "127.0.0.1",
                    port: server.address().port,
                    method: data ? "POST" : "GET",
                    path,
                    headers,
                    agent: client.agent,
                    // Public test credentials, ephemeral self-signed guest certificate.
                    rejectUnauthorized: false,
                    timeout: 22000,
                },
                async (res) => {
                    try {
                        const headersAt = chip.emulated_us();
                        fingerprint = res.socket.getPeerCertificate().fingerprint256;
                        const chunks = [];
                        for await (const bytes of res) chunks.push(bytes);
                        if (res.headers["set-cookie"])
                            client.cookie = res.headers["set-cookie"][0].split(";")[0];
                        let bytes = Buffer.concat(chunks);
                        if (res.headers["content-encoding"] === "gzip") bytes = gunzipSync(bytes);
                        const content =
                            res.headers["content-type"] === "application/json"
                                ? JSON.parse(bytes.toString())
                                : bytes;
                        resolve({
                            status: res.statusCode,
                            headers: res.headers,
                            content,
                            reused: req.reusedSocket,
                            secureAt,
                            headersAt,
                        });
                    } catch (e) {
                        reject(e);
                    }
                },
            );
            req.on("socket", (socket) => {
                if (!req.reusedSocket)
                    socket.once("secureConnect", () => {
                        secureAt = chip.emulated_us();
                    });
            });
            req.on("timeout", () => {
                // Report both clocks without changing the host inactivity limit.
                const hostMs = Date.now() - hostStart;
                const guestMs = Math.round((chip.emulated_us() - guestStart) / 1000);
                req.destroy(
                    new Error(`HTTPS request timed out: ${path} (${hostMs} ms host, ${guestMs} ms guest)`),
                );
            });
            req.on("error", reject);
            if (sendBody) sendBody(req, data).catch((error) => req.destroy(error));
            else req.end(data);
        });
    }
    async function api(name, body, status = 200, client = main) {
        const result = await http("/api/" + name, body, {}, client);
        assert.equal(result.status, status, name + " " + (result.content.error ?? result.status));
        return result.content;
    }
    async function operation(name, form, expected = 200) {
        let response = await api(name, form);
        for (let i = 0; i < 60 && response.operation; ++i) {
            await advance(120);
            const result = await http("/api/operation", { ticket: response.operation });
            response = result.content;
            if (!response.operation)
                assert.equal(result.status, expected, name + " " + (response.error ?? result.status));
        }
        assert.ok(!response.operation);
        return response;
    }
    async function advance(ms) {
        const untilMs = chip.emulated_us() + ms * 1000;
        await until(() => chip.emulated_us() >= untilMs, "time", ms + 500);
    }
    return {
        chip,
        board,
        drive,
        port: server.address().port,
        get connections() {
            return connections;
        },
        get fingerprint() {
            return fingerprint;
        },
        get flash() {
            return flash;
        },
        until,
        advance,
        http,
        api,
        operation,
        // Delay one guest TCP handshake without delaying Webmin or any
        // other device. Hold retransmitted SYN-ACKs on the same port too.
        holdConnect(port) {
            const inject = cable.inject;
            let pending;
            cable.inject = (packet) => {
                const ip = Buffer.from(packet);
                if (
                    ip.length >= 40 &&
                    ip[0] === 0x45 &&
                    ip[9] === 6 &&
                    ip.readUInt16BE(20) === port &&
                    (ip[33] & 0x12) === 0x12
                ) {
                    pending ??= ip;
                    return;
                }
                inject(packet);
            };
            return {
                held: () => Boolean(pending),
                release() {
                    cable.inject = inject;
                    assert.ok(pending);
                    inject(pending);
                },
            };
        },
        // Only isolated trial builds interpret non-IP fixture packets.
        trial(packet) {
            cable.inject(packet);
        },
        address(ip) {
            host = ip + ":18443";
            adapter.move(ip);
        },
        browser() {
            const client = { cookie: "" };
            return (name, body, status) => api(name, body, status, client);
        },
        async stop() {
            loopControl.abort();
            await loop;
            server.close();
        },
    };
}

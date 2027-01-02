import assert from "node:assert/strict";
import { request } from "node:https";
import { setTimeout as delay } from "node:timers/promises";
import { gunzipSync } from "node:zlib";
import { loopback, webPort } from "../../desktop/firmware/host/isolated.mjs";

export { api, fingerprint, waitFor, commission };
let cookie = "",
    fingerprint;
export function signOut() {
    cookie = "";
}
function api(path, body, status = 200, authority = loopback + ":" + webPort) {
    const headers = { Host: authority, Origin: "https://" + authority, "X-Puck": "1", Cookie: cookie };
    const data = body ? Buffer.from(JSON.stringify(body)) : undefined;
    if (data) Object.assign(headers, { "Content-Type": "application/json", "Content-Length": data.length });
    return new Promise((resolve, reject) => {
        const req = request(
            {
                host: loopback,
                port: webPort,
                path: "/api/" + path,
                method: data ? "POST" : "GET",
                headers,
                rejectUnauthorized: false,
                agent: false,
                timeout: 22000,
            },
            async (res) => {
                try {
                    fingerprint = res.socket.getPeerCertificate().fingerprint256;
                    if (res.headers["set-cookie"]) {
                        const header = res.headers["set-cookie"][0];
                        assert.ok(header.endsWith("HttpOnly; Secure; SameSite=None; Partitioned"));
                        cookie = header.split(";")[0];
                    }
                    const chunks = [];
                    for await (const part of res) chunks.push(part);
                    const bytes = Buffer.concat(chunks);
                    const result = JSON.parse(
                        res.headers["content-encoding"] === "gzip" ? gunzipSync(bytes) : bytes,
                    );
                    if (status !== null) assert.equal(res.statusCode, status, path);
                    resolve(status === null ? { result, status: res.statusCode } : result);
                } catch (error) {
                    reject(error);
                }
            },
        );
        req.on("timeout", () => req.destroy(Error("Virtual HTTPS timeout")));
        req.on("error", reject);
        req.end(data);
    });
}

async function operation(name, form, expected = 200) {
    let result = await api(name, form);
    for (let i = 0; i < 60 && result.operation; i++) {
        await delay(160);
        const response = await api("operation", { ticket: result.operation }, null);
        result = response.result;
        assert.equal(response.status, result.operation ? 200 : expected, name);
    }
    assert.ok(!result.operation, name + " timed out");
    return result;
}

async function waitFor(label, check) {
    const deadline = performance.now() + 45000;
    for (let i = 0; i < 90 && performance.now() < deadline; ++i) {
        if (await check()) return;
        await delay(160);
    }
    throw Error("Timed out waiting for " + label);
}
async function commission(devices, step = () => {}, retry = false) {
    step("discover");
    const discovery = await operation("discover", { device: "all" });
    assert.deepEqual(discovery.devices.map((row) => row.device).sort(), [
        "denon",
        "home_assistant",
        "shield",
        "tv",
    ]);
    const host = (device) => discovery.devices.find((row) => row.device === device).host;
    const origin = discovery.devices.find((row) => row.device === "home_assistant").origin;
    assert.equal(origin, "http://192.0.2.12:8123");
    assert.equal(host("denon"), "192.0.2.10");
    await operation("denon", { host: host("denon"), model: "AVR-X3900H" });
    step("tv");
    async function approveTV() {
        await waitFor("TV prompt", () => devices.setup().pending);
        const prompt = devices.setup().pending;
        assert.equal(devices.setup("approve", prompt - 1).pending, prompt);
        devices.setup("approve", prompt);
    }
    await Promise.all([operation("tv", { host: host("tv"), attempt: "room-tv" }), approveTV()]);
    console.log("Discovered all four devices and approved the TV.");
    step("shield");
    const form = { host: host("shield"), attempt: "room-shield" };
    await operation("shield-start", form);
    const stale = devices.setup().code;
    assert.ok(stale?.length === 6);
    if (retry) {
        const wrong = (stale[0] === "0" ? "1" : "0") + stale.slice(1);
        await operation("shield", { ...form, code: wrong }, 400);
        assert.ok(!devices.snapshot().shield.paired);
        await operation("shield-start", form);
    }
    const { code } = devices.setup();
    assert.ok(code?.length === 6 && (!retry || code !== stale));
    await operation("shield", { ...form, code });
    assert.ok(devices.snapshot().shield.paired);
    console.log("Approved the discovered Shield.");
    step("plugs");
    const { token } = devices.setup("token");
    const attempt = "room-assistant";
    const { choices } = await operation("switches", { origin, attempt, allow_http: true, token });
    assert.deepEqual(Object.keys(choices).sort(), [
        "switch.rack_a",
        "switch.rack_b",
        "switch.sofa_a",
        "switch.sofa_b",
    ]);
    const links = { origin, attempt, switches: { sub_a: "switch.rack_a", sub_b: "switch.sofa_b" } };
    await operation("check-links", links);
    await operation("assign", links);
    const trace = JSON.stringify(devices.snapshot());
    for (const secret of [stale, code, token]) assert.ok(!trace.includes(JSON.stringify(secret)));
    assert.ok(!devices.snapshot().events.some(({ action }) => ["key", "control", "edit"].includes(action)));
    console.log("Two plugs exposed four channels. No commands or credentials in the setup trace.");
}

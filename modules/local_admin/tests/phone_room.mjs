// Only the browser is real. Keep the entire HTTP surface inside the test.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { gunzipSync } from "node:zlib";

import assert from "node:assert/strict";

const origin = "https://puck.test";

function assets(packed) {
    const files = new Map();
    if (packed) {
        // In the order emitted by web/pack_room.py.
        for (const [i, path] of [
            "/",
            "/room.js",
            "/room.css",
            "/dial-icons.woff",
            "/Montserrat-Medium.ttf",
        ].entries()) {
            files.set(path, gunzipSync(readFileSync(join(packed, "dashboard" + i + ".gz"))));
        }
        return files;
    }
    const source = (path) => new URL(path, import.meta.url);
    const html = readFileSync(source("../room/room.html"), "ascii");
    files.set("/", html);
    for (const [, name] of html.matchAll(/(?:href|src)="\/([\w.]+\.(?:css|js))"/g)) {
        const file = [
            "../room/" + name,
            "../web/" + name,
            "../../../desktop/firmware/shared/" + name,
            "../../../desktop/remotes/" + name.replace(/^remote_/, ""),
        ]
            .map(source)
            .find(existsSync);
        if (!file) throw Error("Missing Webmin asset " + name);
        files.set("/" + name, readFileSync(file));
    }
    return files;
}

const remote = {
    name: "Living room television with a very long display name",
    image: { width: 320, height: 1300 },
    picture:
        "data:image/svg+xml," +
        encodeURIComponent(
            '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="1300"><rect width="320" height="1300" fill="#172332"/><text x="132" y="798" fill="white">Back</text></svg>',
        ),
    buttons: [
        ["Home", 10],
        ["Back", 750],
        ["Down", 1200],
    ].map(([label, y]) => ({
        label,
        polygon: [
            [100, y],
            [220, y],
            [220, y + 80],
            [100, y + 80],
        ],
    })),
};

export async function phoneRoom(page, packed) {
    const files = assets(packed);
    const inputs = [],
        edits = [],
        removals = [],
        errors = [];
    const artwork = Promise.withResolvers();
    const oldPreview = Promise.withResolvers();
    const unlock = Promise.withResolvers();
    const settings = [];
    const dial = {
        page: "home",
        version: "1",
        serial: 1,
        colors: {},
        commands: [["box", 0, 0, 466, 466, 233, 0x123456, -1]],
        handsets: { roles: ["tv"], revision: "a", views: {} },
    };
    const devices = { denon: "missing", tv: "reporting", shield: "missing", home_assistant: "missing" };
    const state = {
        dial,
        pairing: true,
        watch: { active: true },
        denonRecording: { id: 1, phase: "ready", count: 1, seconds: 0 },
        connected: { tv: true },
        savedAddresses: { tv: "192.0.2.20" },
        readings: { tv: { on: true } },
        checked: {},
        guide: { mode: "available", selected: { tv: true }, devices, revision: "one" },
        health: { devices, switches: [] },
        scenes: [],
        cast: { active: false },
    };
    let downloads = 0;
    const marks = [];
    let picture = 0;
    page.on("pageerror", (error) => errors.push(error.message));
    await page.route("**/*", async (route) => {
        const req = route.request();
        const url = new URL(req.url());
        const path = url.pathname;
        if (url.origin === origin) {
            if (files.has(path)) {
                const type =
                    path === "/"
                        ? "text/html"
                        : path.endsWith(".js")
                          ? "text/javascript"
                          : path.endsWith(".css")
                            ? "text/css"
                            : "application/octet-stream";
                return route.fulfill({ contentType: type, body: files.get(path) });
            }
            if (!packed && ["/dial-icons.woff", "/Montserrat-Medium.ttf"].includes(path))
                return route.fulfill({ status: 404 });
            const request = req.method() + " " + path;
            switch (request) {
                case "GET /api/state":
                    return route.fulfill({ json: state });
                case "GET /api/dial":
                    return route.fulfill({ json: { dial, pairing: state.pairing } });
                case "POST /api/allow-pairing": {
                    const body = req.postDataJSON();
                    if (body.allow && body.password !== "simulated") {
                        return route.fulfill({ status: 401, json: { error: "Check your password." } });
                    }
                    if (body.allow) await unlock.promise;
                    state.pairing = body.allow;
                    return route.fulfill({ json: state });
                }
                case "POST /api/input": {
                    const input = req.postDataJSON();
                    inputs.push(input);
                    if (input.page) dial.page = input.page;
                    dial.version = String(++dial.serial);
                    return route.fulfill({ json: { dial, message: "Accepted", inputVersion: dial.version } });
                }
                case "POST /api/configuration": {
                    const body = req.postDataJSON();
                    settings.push(body.action);
                    if (body.section !== "restore") break;
                    if (body.action === "open") return route.fulfill({ json: { revision: "fresh" } });
                    if (body.action !== "preview") break;
                    const { changes } = JSON.parse(body.draft);
                    if (changes === "old room") {
                        await oldPreview.promise;
                    }
                    return route.fulfill({ json: { changes } });
                }
                case "POST /api/shield-text": {
                    const edit = req.postDataJSON();
                    edits.push(edit);
                    const id = dial.version;
                    dial.version = String(++dial.serial);
                    state.textReceipt = { id, state: "submitted" };
                    delete state.textTarget;
                    return route.fulfill({ json: { textReceipt: { id, state: "pending" } } });
                }
                case "POST /api/forget":
                    removals.push(req.postDataJSON());
                    return route.fulfill({
                        status: 409,
                        json: { error: "Setup changed. Check the saved connection again." },
                    });
                case "POST /api/picture": {
                    assert.deepEqual(req.postDataJSON(), { group: "motion" });
                    const index = picture++;
                    return route.fulfill({
                        json: {
                            session: "one.1.2",
                            checked: 40 + index,
                            tv: {
                                model: "Test TV",
                                input: "HDMI_1",
                                app: "com.webos.app.hdmi1",
                                sound: "external_arc",
                            },
                            receiver: { input: "BD", hdmi_in: "2160p", hdr_in: "HDR10", hdmi_out: "1080p" },
                            settings: {
                                pictureMode: { value: index === 1 ? "sports" : "cinema" },
                                truMotionMode: { value: "smooth" },
                                truMotionBlur: { value: index === 2 ? 5 : 3 },
                                truMotionJudder: { issue: "Not reported" },
                            },
                        },
                    });
                }
                case "POST /api/denon-recording": {
                    const body = req.postDataJSON();
                    assert.deepEqual(body, { action: "download", id: state.denonRecording.id });
                    const row = {
                        at_ms: 1200,
                        read_ms: 48,
                        combined: true,
                        zone: { on: true, input: "Input 1", mode: "Stereo", muted: false, db: -45 },
                        signal: { codec: "PCM", channels: ["FL", "FR"], hdr_in: "HDR10" },
                    };
                    return route.fulfill({
                        json: { id: state.denonRecording.id, text: JSON.stringify(row) + "\n" },
                    });
                }
                case "POST /api/route-recording": {
                    const { action } = req.postDataJSON();
                    if (action === "discard") {
                        delete state.routeRecording;
                        return route.fulfill({ json: {} });
                    }
                    if (action === "start") {
                        marks.length = 0;
                        state.routeRecording = { id: 1, changes: 0, recording: true, seconds: 120 };
                    } else if (["stable", "captions_visible", "no_captions_visible"].includes(action)) {
                        if (action === "stable") {
                            state.routeRecording.tv_gap = {
                                issue: "Unavailable",
                                at_ms: 825,
                                previous_on: false,
                            };
                        }
                        ++state.routeRecording.changes;
                        marks.push({ device: "screen", observed: action, at_ms: 1100 + marks.length * 50 });
                    } else if (action === "download") {
                        return route.fulfill({
                            json: {
                                ...state.routeRecording,
                                events: marks,
                            },
                        });
                    } else break;
                    return route.fulfill({ json: state.routeRecording });
                }
                case "POST /api/remote-view":
                    ++downloads;
                    await artwork.promise;
                    return route.fulfill({ json: { revision: "a", profiles: { tv: remote } } });
                case "POST /api/remote-position": {
                    const { role, view } = req.postDataJSON();
                    dial.handsets.views[role] = view;
                    return route.fulfill({ json: state });
                }
            }
        }
        errors.push(req.method() + " " + url.href);
        return route.abort();
    });
    return {
        inputs,
        edits,
        savedChannels(switches, health) {
            devices.home_assistant = health;
            state.connected.home_assistant = true;
            state.roles = { sub_a: "Front sub", sub_b: "Rear sub" };
            state.profile = { ha: { switches } };
            state.checked.home_assistant = 1770000000;
            state.readings.home_assistant = { sub_a: { state: "on" }, sub_b: { state: "off" } };
        },
        replaceRecording() {
            ++state.denonRecording.id;
        },
        focusShield(revision) {
            const version = dial.version;
            state.textTarget = { version, revision, app: "org.example.verylongsearchpackagename.on.shield" };
            return { version, revision };
        },
        removals,
        errors,
        artwork,
        oldPreview,
        unlock,
        settings,
        origin,
        get downloads() {
            return downloads;
        },
    };
}

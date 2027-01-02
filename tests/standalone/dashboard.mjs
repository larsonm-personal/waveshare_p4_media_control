// Exercise the installed dashboard bundle through its actual start, request,
// display, input and visibility handlers. Only unrelated forms and DOM layout
// are stand-ins. The room, HTTPS, status, build and response headers are real.
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";
import { element } from "../../modules/local_admin/tests/dial_dom.mjs";
import { handsetDialog } from "../../modules/local_admin/tests/handset_dialog.mjs";
import { firmwareTest } from "../../modules/local_admin/tests/firmware.mjs";
import { preferencesTest } from "../../modules/local_admin/tests/preferences.mjs";

function preview() {
    const pointer = (size) => ({
        ...element(),
        setPointerCapture() {},
        getBoundingClientRect() {
            return { left: (534 - size) / 2, top: (534 - size) / 2, width: size, height: size };
        },
    });
    const svg = pointer(466);
    const rim = { ...pointer(534), style: { setProperty() {}, removeProperty() {} } };
    const dial = {
        ...pointer(534),
        querySelector: (key) => (key === ".dialRim" ? rim : svg),
        addEventListener(name, callback) {
            this[name] = callback;
        },
    };
    const nodes = { ".dialKnob": dial, svg, p: element(), output: {}, ".pageTabs": element() };
    return {
        ...element(),
        hidden: true,
        querySelector: (key) => nodes[key],
        swipe(from, to) {
            const point = (y) => ({
                target: svg,
                pointerId: 1,
                button: 0,
                isPrimary: true,
                clientX: 267,
                clientY: y + 34,
            });
            svg.onpointerdown(point(from));
            svg.onpointermove(point(to));
            svg.onpointerup(point(to));
        },
    };
}

export async function dashboardTest(room) {
    const html = (await room.http("/")).content.toString();
    const build = html.match(/data-build="([0-9a-f]+)"/)[1];
    const scripts = (await room.http("/room.js?v=" + build)).content.toString().split(/\r?\n;\r?\n/);
    await handsetDialog(scripts.find((script) => script.includes("function setupHandsets(")));
    const approvals = scripts.find((script) => script.includes("function bindEditor("));
    await preferencesTest(approvals);
    await firmwareTest(
        approvals,
        scripts.find((script) => script.includes("function bindFirmware(")),
    );
    const live = scripts.filter((text) =>
        /function (dialKnob|dialPreview|dialFeed|sendInput|dashboard|bindEditor|bindFirmware|bindGuide|bindPreview|bindHealth)\(/.test(
            text,
        ),
    );
    assert.equal(live.length, 10);
    const display = preview();
    let reloads = 0,
        painted = 0,
        inFlight = 0,
        hold,
        silent;
    const requests = [];
    const nodes = new Map([
        ["dialPreview", display],
        ["draftPreview", preview()],
    ]);
    const document = {
        hidden: true,
        documentElement: { dataset: { build }, style: { setProperty() {} } },
        getElementById(id) {
            if (!nodes.has(id))
                nodes.set(id, {
                    ...element(),
                    dataset: {},
                    // A close listener must not replace the dialog's close method.
                    listeners: new Map(),
                    addEventListener(name, callback) {
                        if (!this.listeners.has(name)) this.listeners.set(name, []);
                        this.listeners.get(name).push(callback);
                    },
                    showModal() {
                        assert.ok(!this.open);
                        this.open = true;
                    },
                    close() {
                        if (!this.open) return;
                        this.open = false;
                        for (const handler of this.listeners.get("close") ?? []) handler();
                        this.onclose?.();
                    },
                    toggleAttribute(name, on) {
                        this[name] = on;
                    },
                });
            return nodes.get(id);
        },
        querySelectorAll: () => [],
        addEventListener(name, callback) {
            this[name] = callback;
        },
        createElementNS: element,
        createElement: element,
    };
    const dashboard = document.getElementById("dashboard");
    dashboard.hidden = true;
    const inert = () => {};
    const browser = runInNewContext(
        live.join("\n;\n") +
            "\n;({state:()=>current,api,sendInput,stopUpdates,pollState,deferState:()=>clearTimeout(stateTimer)})",
        {
            document,
            setTimeout(callback, ms) {
                if (silent && ms === 6000) {
                    silent.expire = callback;
                    return 0;
                }
                return setTimeout(callback, ms);
            },
            clearTimeout,
            performance,
            AbortController,
            window: { addEventListener() {} },
            location: {
                reload() {
                    ++reloads;
                },
            },
            bindIrLearning: () => inert,
            setupRoutes: () => inert,
            setupHandsets: () => inert,
            setupRemoteEditor: () => ({ show: inert }),
            settingsEditor: inert,
            showSetup: inert,
            showSavedLinks: inert,
            presentReadings() {
                ++painted;
            },
            setupRecording: inert,
            setupEnrollment: inert,
            setupInputs: inert,
            async fetch(path, options) {
                if (silent) {
                    silent.calls.push({ path, signal: options.signal });
                    return silent.promise;
                }
                const input = options.body && JSON.parse(options.body);
                const entry = { path, input, options, start: performance.now() };
                requests.push(entry);
                const view = path === "/api/dial";
                if (view) ++inFlight;
                try {
                    const result = await room.http(path, input, options.headers);
                    entry.got = performance.now();
                    entry.status = result.status;
                    if (view || path === "/api/input") entry.version = result.content?.dial?.version;
                    const task = hold?.path === path ? hold : undefined;
                    if (task) {
                        hold = undefined;
                        task.captured(entry);
                        if (!task.body) await task.delay;
                    }
                    return {
                        status: task?.body ? 401 : result.status,
                        ok: result.status === 200,
                        headers: { get: (key) => result.headers[key.toLowerCase()] },
                        json: async () => {
                            if (task?.body) await task.delay;
                            return result.content;
                        },
                    };
                } finally {
                    if (view) --inFlight;
                }
            },
        },
    );
    function pause(path, body = false) {
        const { promise, resolve } = Promise.withResolvers();
        const gate = Promise.withResolvers();
        hold = { path, body, captured: resolve, delay: gate.promise };
        return { ready: promise, resume: gate.resolve };
    }
    const dial = () => browser.state()?.dial;
    const posts = () => requests.filter((row) => row.path === "/api/input");
    const now = () => performance.now();
    const position = () => dial()?.commands.find((op) => op[0] === "list")?.[5];
    try {
        // Restoring a tab can finish sign-in before it becomes visible.
        // The initial frame was never displayed. Require a fresh read.
        await room.until(() => !dashboard.hidden, "authorized background tab");
        assert.equal(painted, 0);
        assert.equal(browser.state(), undefined);
        assert.deepEqual(
            requests.map((row) => row.path),
            ["/api/state"],
        );
        document.hidden = false;
        document.visibilitychange();
        assert.equal(document.getElementById("interrupted").open, true);
        await room.until(() => painted, "mounted dashboard");
        assert.equal(requests[1].path, "/api/state");
        assert.equal(document.getElementById("interrupted").open, false);
        assert.equal(display.hidden, false);
        assert.equal(dial().page, "handset");
        // Hold the first periodic dashboard response independently. A slow
        // host can otherwise legitimately repaint from /api/state before
        // the delayed dial response arrives.
        browser.deferState();
        const delayed = pause("/api/dial");
        const old = await delayed.ready;
        assert.equal(old.status, 304);
        assert.ok(old.options.headers["If-None-Match"]);
        const full = pause("/api/state");
        const fullJob = browser.pollState();
        const staleState = await full.ready;
        assert.equal(staleState.status, 200);
        const before = painted;
        const first = now();
        await browser.sendInput({ page: "settings" });
        assert.equal(posts().at(-1).status, 200);
        assert.equal(inFlight, 1);
        assert.equal(dial().page, "handset");
        await room.advance(190);
        assert.equal(inFlight, 1);
        delayed.resume();
        await room.until(() => dial().page === "settings", "picture after receipt");
        assert.equal(painted, before);
        const loaded = now();
        full.resume();
        await fullJob;
        assert.equal(painted, before);
        assert.equal(dial().page, "settings");
        const rows = display.querySelector("svg").children.find((n) => n.attrs["clip-path"]).children[0];
        const waiting = pause("/api/input");
        display.swipe(300, 235);
        display.swipe(250, 190);
        const feedback = now();
        assert.equal(rows.attrs.transform, "translate(0,-125)");
        const ack = await waiting.ready;
        assert.equal(ack.status, 200);
        await room.until(() => position() === 65, "picture before receipt");
        assert.equal(posts().length, 2);
        console.log("First settings drag to matching frame, host ms", Math.round(now() - feedback));
        // Force one case past the stale detent deadline on fast hosts too.
        await room.until(() => now() - feedback >= 1300, "delayed settings receipt");
        waiting.resume();
        try {
            await room.until(() => position() === 125, "swipes reconciled");
        } catch (error) {
            console.error(
                "swipe state",
                JSON.stringify({
                    position: position(),
                    version: dial()?.version,
                    posts: posts().map((p) => [p.input?.gesture, p.input?.version, p.status, p.version]),
                    frames: requests
                        .filter((p) => p.path === "/api/dial" && p.status === 200)
                        .slice(-6)
                        .map((p) => p.version),
                    preview: rows.attrs.transform,
                }),
            );
            throw error;
        }
        // A queued drag is resumed as a centered delta in the new viewport.
        assert.deepEqual(
            posts()
                .slice(1)
                .map((row) => row.input.gesture),
            ["touch 233 300 233 235", "touch 233 263 233 203"],
        );
        const settled = now();
        console.log(
            "Packed browser host ms until delayed frame / local SVG transform / two reconciled frames",
            ...[loaded - first, feedback - loaded, settled - loaded].map((x) => Math.round(x * 10) / 10),
        );
        // A hidden page aborts an outstanding GET and drops its validator.
        const stale = pause("/api/dial");
        const reader = await stale.ready;
        document.hidden = true;
        document.visibilitychange();
        assert.equal(reader.options.signal.aborted, true);
        assert.equal(display.hidden, true);
        const count = requests.length;
        const prior = dial().version;
        await room.api("input", { version: prior, page: "home" });
        await room.advance(230);
        assert.equal(requests.length, count);
        document.hidden = false;
        document.visibilitychange();
        await room.until(() => dial().page === "home" && !display.hidden, "full resume");
        assert.equal(requests[count].path, "/api/state");
        stale.resume();
        assert.notEqual(dial().version, prior);
        const intervening = pause("/api/dial");
        await intervening.ready;
        await room.api("input", { version: dial().version, page: "settings" });
        await browser.sendInput({ page: "shortcuts" });
        assert.equal(posts().at(-1).status, 409);
        intervening.resume();
        await room.until(() => dial().page === "settings", "refresh after conflict");
        await room.advance(120);
        assert.equal(posts().length, 4);
        // The transport deliberately ignores abort. First stall the dial
        // response, then an old 401 body. Neither may affect a new login.
        const interrupted = document.getElementById("interrupted");
        for (const path of ["/api/dial", "/api/state"]) {
            const frozen = pause(path, path === "/api/state");
            if (path === "/api/state") void browser.pollState();
            const hung = await frozen.ready;
            await room.until(() => interrupted.open, "bounded " + path, 16000);
            assert.ok(hung.options.signal.aborted);
            const serial = dial().serial;
            const count = requests.length;
            await browser.sendInput({ page: "shortcuts" });
            assert.equal(requests.length, count);
            assert.equal(posts().length, 4);
            const next = pause("/api/state");
            const recovery = browser.pollState();
            await next.ready;
            assert.equal(requests[count].path, "/api/state");
            assert.equal(interrupted.open, true);
            await browser.sendInput({ page: "shortcuts" });
            next.resume();
            await recovery;
            assert.equal(interrupted.open, false);
            assert.ok(dial().serial >= serial);
            frozen.resume();
            await room.advance(150);
            assert.equal(posts().length, 4);
            assert.equal(dial().page, "settings");
        }
        // The server accepted the input. Its reply never reached the
        // browser. The new state must win over any queued release.
        const lost = pause("/api/input");
        const pending = browser.sendInput({ page: "home" });
        const accepted = await lost.ready;
        assert.equal(accepted.status, 200);
        await browser.sendInput({ guide: false });
        await room.until(() => interrupted.open, "lost input reply", 16000);
        assert.ok(accepted.options.signal.aborted);
        await pending;
        assert.match(document.getElementById("feedback").textContent, /Check the device/);
        await browser.sendInput({ page: "shortcuts" });
        await browser.pollState();
        assert.equal(interrupted.open, false);
        assert.equal(dial().page, "home");
        lost.resume();
        await room.advance(300);
        assert.equal(posts().length, 5);
        // Simulate loss before any request reaches the firmware. Drive
        // the real deadline without waiting for each sign-in timeout.
        browser.stopUpdates();
        for (const name of [
            "login",
            "logout",
            "allow-pairing",
            "remote-view",
            "operation",
            "refresh",
            "discover",
            "remote-settings",
            "denon-recording",
            "volume-limit",
        ]) {
            silent = { ...Promise.withResolvers(), calls: [] };
            const reply = browser.api(name, {});
            assert.equal(silent.calls[0].path, "/api/" + name);
            silent.expire();
            await assert.rejects(reply, /did not reply/);
            assert.ok(silent.calls[0].signal.aborted);
            silent.resolve({ status: 401 });
            await Promise.resolve();
            assert.equal(silent.calls.length, 1);
        }
        silent = undefined;
        assert.equal(reloads, 0);
        assert.ok(requests.every((row) => row.options.headers["X-Puck-Build"] === build));
        console.log(
            "Packed Webmin, hidden startup, ordered motion, expired reads, stalled setup, late login refusal and lost input without replay passed.",
        );
    } finally {
        browser.stopUpdates();
    }
}

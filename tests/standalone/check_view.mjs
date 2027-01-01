// Run the shipping SVG handlers against the actual ESP-EMU HTTPS room.
import assert from "node:assert/strict";
import "../../modules/local_admin/tests/check_feed.mjs";
import "../../modules/local_admin/tests/check_firmware.mjs";
import "../../modules/local_admin/tests/check_knob.mjs";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { element } from "../../modules/local_admin/tests/dial_dom.mjs";
import { openRoom, password } from "./board.mjs";
import { dashboardTest } from "./dashboard.mjs";

const source = (name) =>
    readFileSync(new URL("../../modules/local_admin/web/" + name, import.meta.url), "utf8");
const preview = runInNewContext(source("dial_knob.js") + source("dial_svg.js") + "\ndialPreview", {
    setTimeout,
    clearTimeout,
    performance,
    document: { createElementNS: element, createElement: element },
});
const [folder, image] = process.argv.slice(2);
const room = await openRoom(folder, image);
let rotation;
const rim = {
    ...element(),
    style: {
        setProperty(name, value) {
            assert.equal(name, "--rotation");
            rotation = value;
        },
        removeProperty() {
            rotation = undefined;
        },
    },
    setPointerCapture() {},
};
const svg = {
    ...element(),
    getBoundingClientRect: () => ({ left: 34, top: 34, width: 466, height: 466 }),
    setPointerCapture() {},
};
const dial = {
    querySelector: (key) => (key === ".dialRim" ? rim : svg),
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 534, height: 534 }),
    addEventListener(name, callback) {
        this[name] = callback;
    },
};
const nodes = { ".dialKnob": dial, svg, p: element(), output: {}, ".pageTabs": element() };
const sent = [];
const view = preview({ querySelector: (key) => nodes[key] }, (version, gesture) =>
    sent.push({ version, gesture }),
);
const pointer = (x, y) => ({
    target: svg,
    pointerId: 1,
    button: 0,
    isPrimary: true,
    clientX: x + 34,
    clientY: y + 34,
});
function swipe(from, to, x = 233) {
    svg.onpointerdown(pointer(x, from));
    svg.onpointermove(pointer(x, to));
    svg.onpointerup(pointer(x, to));
}
function wheel(x, deltaY, ctrlKey = false) {
    let taken = false;
    dial.wheel({
        target: rim,
        clientX: x,
        clientY: 267,
        deltaY,
        ctrlKey,
        stopPropagation() {},
        preventDefault() {
            taken = true;
        },
    });
    return taken;
}
let frame;
function show(next) {
    frame = next.dial;
    view.live(frame.commands, frame.version);
}
const position = () => frame.commands.find((row) => row[0] === "list")[5];
const imageY = () => frame.commands.find((row) => row[0] === "handset")[2];
async function send(postFirst = false) {
    assert.equal(sent.length, 1);
    const input = sent.shift();
    const ack = await room.api("input", input);
    assert.equal(ack.dial.commands, undefined);
    assert.equal(ack.readings, undefined);
    assert.equal(ack.inputVersion, ack.dial.version);
    if (postFirst) view.inputResult(204, ack.inputVersion);
    show(await room.api("dial"));
    assert.ok(frame.serial >= ack.dial.serial);
    if (!postFirst) view.inputResult(204, ack.inputVersion);
    return input.gesture;
}

try {
    await room.until(() => room.board.serial.includes("Webmin ready"), "ready");
    const dialPath = "/api/dial";
    await room.api("dial", undefined, 401);
    const login = async () => {
        const value = await room.http("/api/login", { password }, { Cookie: "" });
        assert.equal(value.status, 200);
        return value.headers["set-cookie"][0].split(";")[0];
    };
    const primary = await login();
    const full = await room.http("/api/state");
    const state = full.content;
    const bytes = (data) => Buffer.byteLength(JSON.stringify(data));
    const sample = async (tag = "", cookie = primary, more = {}) => {
        const start = room.chip.emulated_us();
        const reply = await room.http(dialPath, null, { Cookie: cookie, "If-None-Match": tag, ...more });
        return { ...reply, us: room.chip.emulated_us() - start };
    };
    const firstView = await sample();
    const stamp = firstView.headers.etag;
    assert.equal(firstView.status, 200);
    assert.ok(stamp && !stamp.includes(primary.split("=")[1]));
    assert.equal(full.headers["x-puck-dial-tag"], stamp);
    assert.equal(full.headers.etag, undefined);
    assert.match(firstView.headers["cache-control"], /no-store/);
    assert.deepEqual(firstView.content.dial.commands, state.dial.commands);
    assert.equal(firstView.content.dial.version, state.dial.version);
    for (const key of [
        "readings",
        "connected",
        "checked",
        "savedAddresses",
        "profile",
        "roles",
        "volumeLimit",
        "message",
    ])
        assert.ok(!(key in firstView.content));
    assert.equal(firstView.content.dial.output, undefined);
    assert.equal(bytes(firstView.content) < bytes(state), true);
    const hit = await sample(stamp);
    assert.equal(hit.status, 304);
    assert.equal(hit.content.length, 0);
    assert.equal(hit.headers.etag, stamp);
    // Warm alternating requests share one authenticated idle page. The
    // wall clock includes the loopback bridge. Guest us are independent.
    const times = { state: [], dial: [], same: [], ready: [] };
    for (let repeat = 0; repeat < 9; ++repeat) {
        const cases = Object.keys(times);
        if (repeat % 2) cases.reverse();
        for (const kind of cases) {
            const start = room.chip.emulated_us();
            const wall = performance.now();
            const reply = kind === "same" ? await sample(stamp) : await room.http("/api/" + kind);
            const host = performance.now() - wall;
            assert.equal(reply.status, kind === "same" ? 304 : 200);
            times[kind].push([room.chip.emulated_us() - start, Math.round(host * 10) / 10]);
        }
    }
    for (const [kind, rows] of Object.entries(times)) {
        const dist = (i) => rows.map((row) => row[i]).sort((a, b) => a - b);
        console.log(
            "read",
            kind,
            "guest us median/worst",
            dist(0)[4],
            dist(0)[8],
            "host ms median/worst",
            dist(1)[4],
            dist(1)[8],
        );
    }
    // Only the exact serial under the current login's prefix is a hit.
    // Malformed validators still receive the complete authorized dial.
    const split = stamp.lastIndexOf("-") + 1;
    const suffix = stamp.slice(split);
    for (const invalid of [
        stamp.slice(0, split) + "0" + suffix,
        stamp.slice(0, split) + "+" + suffix,
        "W/" + stamp,
        stamp + ", " + stamp,
    ]) {
        const miss = await sample(invalid);
        assert.equal(miss.status, 200);
        assert.equal(miss.headers.etag, stamp);
        assert.deepEqual(miss.content.dial.commands, state.dial.commands);
    }
    const dashboard = await room.http("/api/state", null, { Cookie: primary, "If-None-Match": stamp });
    assert.equal(dashboard.status, 200);
    assert.equal(dashboard.headers["x-puck-dial-tag"], stamp);
    assert.equal((await sample(stamp, primary, { "X-Puck-Build": "old" })).status, 409);
    assert.equal((await sample(stamp, primary, { "X-Puck": "0" })).status, 403);
    await room.api("dial", {}, 400);
    // Successful authentication also enforces a one-second interval.
    await room.advance(1050);
    const secondary = await login();
    const other = await sample(stamp, secondary);
    assert.equal(other.status, 200);
    assert.notEqual(other.headers.etag, stamp);
    assert.equal((await sample(other.headers.etag, secondary)).status, 304);
    assert.equal((await sample(stamp)).status, 304);
    await room.advance(1050);
    const active = await room.http("/api/allow-pairing", { allow: true, password }, { Cookie: primary });
    assert.equal(active.status, 200);
    const grant = await sample(stamp);
    assert.equal(grant.status, 200);
    assert.equal(grant.content.pairing, true);
    assert.equal(grant.content.volumeLimit, undefined);
    assert.equal((await sample(other.headers.etag, secondary)).content.pairing, false);
    await room.advance(1050);
    await room.api("allow-pairing", { allow: true, password });
    const takeover = await sample(grant.headers.etag, primary);
    assert.equal(takeover.status, 200);
    assert.equal(takeover.content.pairing, false);
    // Keep the second login for all further calls.
    const current = await sample("", secondary);
    assert.equal(current.status, 200);
    show(current.content);
    // Even a valid action cannot carry another action, a simulated device
    // response or a code reserved for a local menu. Denials consume no input.
    for (const bad of [
        { page: "settings", delivery: "sent" },
        { page: "settings", guide: true },
        { page: "choices" },
        { usage: 40.9 },
        { usage: 4, modifier: "ctrl" },
        { remote: "receiver", key: "up" },
        { gesture: "touch 1 2 3 466" },
        { gesture: "turn 1", readings: {} },
    ])
        await room.api("input", { version: frame.version, ...bad }, 400);
    await room.api("input", { version: "0" + frame.version, page: "settings" }, 409);
    await room.api("input", { version: frame.version, handset: "tv", x: 1, y: 2 }, 409);
    assert.equal((await sample(current.headers.etag, secondary)).status, 304);
    console.log(
        "Dashboard and public dial bytes",
        bytes(state),
        bytes(firstView.content),
        "unchanged body",
        hit.content.length,
        "guest us changed/unchanged",
        firstView.us,
        hit.us,
    );
    async function page(page) {
        await room.api("input", { page, version: frame.version });
        show(await room.api("dial"));
        assert.equal(frame.page, page);
    }
    // The tap belongs to a greyed control and can only show a hint.
    await page("home");
    const ignored = { version: frame.version, gesture: "touch 233 55 233 55" };
    const hint = await room.api("input", ignored);
    assert.ok(hint.receipt, JSON.stringify([frame.page, hint.dial.page, hint.dial.feedback]));
    assert.equal(hint.dial.feedback.id, hint.receipt);
    assert.equal(hint.dial.feedback.state, "blocked");
    assert.equal(hint.dial.feedback.text, "Set volume limit");
    await room.api("input", ignored, 409);
    show(await room.api("dial"));
    assert.equal(frame.feedback.id, hint.receipt);
    await page("settings");
    assert.ok(!JSON.stringify(frame.commands).includes("Set volume limit"));
    const rimStart = rotation;
    assert.equal(wheel(267, -100), true);
    assert.equal(sent.length, 0);
    assert.equal(wheel(267, 100, true), false);
    assert.equal(wheel(553, 100), false);
    const rows = svg.children.find((node) => node.attrs["clip-path"]).children[0];
    swipe(300, 235);
    swipe(250, 190);
    assert.equal(rows.attrs.transform, "translate(0,-125)");
    const old = frame.version;
    const first = await send(true);
    assert.equal(first, "touch 233 300 233 235");
    assert.equal(position(), 65);
    await room.api("input", { version: old, gesture: first }, 409);
    assert.equal(rows.attrs.transform, "translate(0,-60)");
    await send();
    assert.equal(position(), 125);
    assert.equal(rows.attrs.transform, "translate(0,0)");
    assert.equal(rotation, rimStart);
    wheel(267, 100);
    wheel(267, 100);
    wheel(267, -100);
    wheel(267, -100);
    await send();
    await send(true);
    assert.equal(position(), 125);
    assert.equal(rotation, rimStart);
    assert.equal(wheel(515, -100), true);
    assert.equal(await send(), "turn 1");
    assert.equal(rotation, "6deg");
    await page("home");
    wheel(267, 100);
    assert.equal(await send(), "turn -1");
    assert.equal(rotation, "0deg");
    // Crossing a shortcut and coming back is never a tap.
    svg.onpointerdown(pointer(307, 75));
    svg.onpointermove(pointer(307, 98));
    svg.onpointerup(pointer(307, 75));
    assert.equal(sent.length, 0);
    swipe(75, 75, 307);
    await send();
    assert.equal(frame.page, "handsets");
    swipe(133, 133, 340);
    await send();
    assert.equal(frame.panel_role, "tv");
    assert.ok(frame.commands.some((row) => row[0] === "text" && row[4].includes("Close")));
    const initial = imageY();
    wheel(267, 100);
    await send(true);
    assert.equal(imageY(), initial - 40);
    assert.equal(rotation, "0deg");
    wheel(515, -100);
    assert.equal(await send(), "turn 1");
    assert.equal(imageY(), initial - 88);
    assert.equal(room.board.pulses, 0);
    // The public picture may advance during a local hold. Even a POST
    // echoing the newest version cannot take that contact.
    room.board.pointer({ x: 225, y: 260 });
    await room.advance(150);
    const held = await room.api("dial");
    await room.api("input", { version: held.dial.version, page: "home" }, 409);
    room.board.pointer({ x: 225, y: 174 });
    room.board.pointer(null);
    await room.advance(320);
    assert.equal((await room.api("dial")).dial.page, "handset");
    await room.api("input", { version: held.dial.version, page: "home" }, 409);
    await room.api("logout", {});
    await room.http("/api/logout", {}, { Cookie: primary });
    assert.equal((await sample(takeover.headers.etag, primary)).status, 401);
    assert.equal((await sample(current.headers.etag, secondary)).status, 401);
    const reopened = await login();
    assert.equal((await room.api("dial")).dial.page, "handset");
    await dashboardTest(room);

    // Every login has its own validator. Six readers share the same picture.
    // Retiring the setup owner on the seventh login must invalidate old input
    // without changing pages or granting any of the other logins setup access.
    const beforeGrant = await sample("", reopened);
    await room.advance(1050);
    const owner = await room.api("allow-pairing", { allow: true, password });
    assert.equal(owner.pairing, true);
    assert.equal(owner.dial.paint, beforeGrant.content.dial.paint);
    await room.api("input", { version: beforeGrant.content.dial.version, page: "home" }, 409);
    const viewers = [reopened];
    for (let i = 1; i < 6; ++i) {
        await room.advance(1050);
        viewers.push(await login());
    }
    const tags = new Set();
    for (const cookie of viewers) {
        const image = await sample("", cookie);
        assert.equal(image.status, 200);
        assert.equal(image.content.pairing, cookie === reopened);
        assert.equal(image.content.dial.paint, owner.dial.paint);
        tags.add(image.headers.etag);
        assert.equal((await sample(image.headers.etag, cookie)).status, 304);
    }
    assert.equal(tags.size, 6);
    await room.advance(1050);
    const latest = await login();
    assert.equal((await sample("", reopened)).status, 401);
    for (const cookie of [...viewers.slice(1), latest]) {
        const image = await sample("", cookie);
        assert.equal(image.status, 200);
        assert.equal(image.content.pairing, false);
        assert.equal(image.content.dial.page, owner.dial.page);
        assert.equal(image.content.dial.paint, owner.dial.paint);
        assert.notEqual(image.content.dial.version, owner.dial.version);
    }
    await room.api("input", { version: owner.dial.version, page: "home" }, 409);
    await room.advance(1050);
    await room.api("login", { password });
    assert.equal((await sample("", latest)).status, 401);
    assert.equal((await sample("", viewers[1])).status, 200);
    console.log("Six scoped readers, oldest-session eviction and in-place replacement passed.");

    // Check local navigation with the installed layout and the real contact
    // queue. The fixed exit differs from a Back key on the pictured device.
    const tap = async (x, y, expected) => {
        room.board.pointer({ x, y });
        room.board.pointer(null);
        await room.advance(560);
        show(await room.api("dial"));
        assert.equal(frame.page, expected);
    };
    show(await room.api("dial"));
    await page("home");
    await page("settings");
    await tap(233, 411, "home");
    await tap(233, 411, "scenes");
    // The shared edge belongs to the gear, never the scene below it.
    await tap(272, 411, "scene-preview");
    await tap(233, 411, "scenes");
    await tap(273, 411, "settings");
    room.board.turn(-35);
    await room.advance(750);
    show(await room.api("dial"));
    const priorRow = frame.row;
    assert.ok(priorRow > 0);
    const network = frame.commands.find((row) => row[0] === "text" && row[4] === "Network info");
    assert.ok(network && network[2] >= 120 && network[2] <= 350);
    await tap(233, network[2], "network");
    await tap(233, 411, "settings");
    assert.equal(frame.row, priorRow);
    await tap(233, 411, "scenes");
    await tap(233, 51, "home");
    console.log("Home and Scenes routes through Settings and Network info kept the list position.");
    console.log(
        "Webmin face, bezel, reversal, held shortcut, 65 + 60 px, handset and ordered receipts passed.",
    );
    process.exit(0);
} catch (error) {
    console.error(error, room.board.serial.slice(-600));
    process.exit(1);
}

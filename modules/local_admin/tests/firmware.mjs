// Exercise lost replies from the real browser controller with tiny fake
// blocks. The signed emulator run separately checks firmware and boot slots.
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";
import { createHash, webcrypto } from "node:crypto";

async function test(mode, approvals, source) {
    const elements = new Map();
    const el = (key) => {
        if (!elements.has(key))
            elements.set(key, {
                hidden: true,
                disabled: false,
                showModal() {
                    this.open = true;
                },
                close() {
                    this.open = false;
                },
            });
        return elements.get(key);
    };
    const requests = [],
        bytes = new Blob(["abcdefghijkl"]);
    const document = new EventTarget();
    document.hidden = false;
    const hide = () => {
        document.hidden = true;
        document.dispatchEvent(new Event("visibilitychange"));
    };
    let request;
    const ready = (offset) => ({ state: "ready", offset, request, transfer: "file1", block: 4 });
    const build = { version: "1.0.0", build: "1000" };
    const hash = createHash("sha256").update("abcdefghijkl").digest("hex");
    const review = {
        kind: "Update",
        current: build,
        proposed: { version: "1.1.0", build: "1001", built: "now", summary: "new" },
        bytes: bytes.size + (mode === "wrong length" ? 1 : 0),
        sha256: mode === "wrong hash" ? "0".repeat(64) : hash,
    };
    let offset = 0,
        finalChecks = 0;
    async function api(name, body) {
        if (name === "firmware") {
            requests.push(body.action);
            if (body.action === "open") return { available: true, current: build, min: 1, max: 100 };
            if (body.action === "begin") {
                request = body.request;
                assert.equal(body.sha256, hash);
                assert.equal(body.size, bytes.size);
                assert.match(request, /^[0-9a-f]{24}$/);
                return { state: "waiting", request, code: "012345", seconds: 60 };
            }
            assert.equal(body.request, request);
            if (body.action === "cancel") {
                if (mode === "lost cancel") throw Error("Cancellation reply lost.");
                if (mode === "committed") return { state: "verifying", request };
                return { state: "cancelled", request };
            }
            assert.equal(body.action, "status");
            if (!offset && mode === "withdraw") {
                // The user withdraws just as approval arrives.
                el("withdrawReview").onclick();
            }
            if (!offset && mode === "already hidden") hide();
            if (mode === "stale") return ready(0);
            if (offset === 4 && mode === "wrong request")
                return { ...ready(offset), request: "anotherRequest" };
            if (offset === 4 && mode === "early review") return { state: "review", request, review };
            if (offset === 4 && mode === "early verification") return { state: "verifying", request };
            if (offset === bytes.size) {
                finalChecks++;
                if (mode === "other install") return { state: "restarting", request: "other" };
                if (mode === "already restarting") return { state: "restarting", request };
                if (mode === "already verifying" || mode === "verification failed") {
                    if (finalChecks === 1) return { state: "verifying", request };
                    assert.ok(el("uploadProgress").hidden);
                    assert.ok(el("cancelFirmware").hidden);
                    assert.match(el("firmwareMessage").textContent, /Checking the signature/);
                    return mode === "verification failed"
                        ? { state: "failed", request, detail: "Signature rejected" }
                        : { state: "restarting", request };
                }
                if (!el("firmwareReview").hidden) return { state: "restarting", request };
                return { state: "review", request, review };
            }
            return ready(offset);
        }
        requests.push(body.offset);
        assert.equal(name, "firmware-image");
        assert.equal(body.transfer, "file1");
        assert.equal(body.offset, offset);
        assert.equal(await body.bytes.text(), "abcdefghijkl".slice(offset, offset + 4));
        offset += 4;
        if (mode === "abort" || mode === "lost cancel") el("cancelFirmware").onclick();
        if (mode === "hidden") hide();
        if (offset === 12 && mode === "last block") {
            hide();
            return { state: "review", request, review };
        }
        if (offset === 12 && mode === "unexpected receipt") return { state: "restarting", request };
        if (offset === 4 || offset === 12) throw Error("Reply lost");
        return ready(offset);
    }
    const bind = runInNewContext(approvals + "\n" + source + "\nbindFirmware", {
        el,
        api,
        AbortController,
        document,
        crypto: webcrypto,
        RejectedRequest: class extends Error {},
        withSetup: (task) => task(),
        show: (key, visible) => {
            el(key).hidden = !visible;
        },
        write: (key, text) => {
            el(key).textContent = text;
        },
        report: (key, text) => {
            el(key).textContent = text;
        },
        setTimeout: (fn) => {
            if (mode === "committed" && !el("firmwareReview").hidden && !el("cancelFirmware").hidden)
                el("cancelFirmware").onclick();
            queueMicrotask(fn);
        },
    });
    bind();
    await el("openFirmware").onclick();
    el("firmwareInput").files = [bytes];
    el("firmwareInput").onchange();
    assert.equal(el("beginFirmware").disabled, false);
    await el("beginFirmware").onclick();
    assert.equal(el("closeFirmware").disabled, false);
    assert.equal(el("localReview").open, false);
    assert.deepEqual(requests.splice(0, 3), ["open", "begin", "status"]);
    if (mode === "withdraw" || mode === "already hidden") {
        assert.deepEqual(requests, ["cancel"]);
        assert.match(el("firmwareMessage").textContent, /Cancelled/);
    } else if (mode === "abort" || mode === "hidden") {
        assert.deepEqual(requests, [0, "cancel"]);
        assert.match(el("firmwareMessage").textContent, /Cancelled/);
    } else if (mode === "lost cancel") {
        assert.deepEqual(requests, [0, "cancel"]);
        assert.match(el("firmwareMessage").textContent, /Cancellation reply lost/);
    } else if (mode === "wrong hash" || mode === "wrong length") {
        assert.deepEqual(requests, [0, "status", 4, 8, "status", "cancel"]);
        assert.match(el("firmwareMessage").textContent, /different file/);
        assert.ok(el("firmwareReview").hidden);
    } else if (mode === "last block") {
        assert.deepEqual(requests, [0, "status", 4, 8, "cancel"]);
        assert.ok(el("firmwareReview").hidden);
    } else if (mode === "committed") {
        assert.deepEqual(requests, [0, "status", 4, 8, "status", "cancel", "status"]);
        assert.match(el("firmwareMessage").textContent, /Verified/);
    } else if (["already verifying", "already restarting", "verification failed"].includes(mode)) {
        const expected = [0, "status", 4, 8, "status"];
        if (mode !== "already restarting") expected.push("status");
        assert.deepEqual(requests, expected);
        assert.ok(el("firmwareReview").hidden);
        assert.match(
            el("firmwareMessage").textContent,
            mode === "verification failed" ? /Signature rejected/ : /Verified/,
        );
    } else if (mode === "other install" || mode === "unexpected receipt") {
        const expected = [0, "status", 4, 8];
        if (mode === "other install") expected.push("status");
        assert.deepEqual(requests, [...expected, "cancel"]);
        assert.match(el("firmwareMessage").textContent, /Upload stopped/);
    } else if (["stale", "wrong request", "early review", "early verification"].includes(mode)) {
        assert.deepEqual(requests, [0, "status", "cancel"]);
        assert.match(el("firmwareMessage").textContent, /Upload stopped/);
    } else {
        assert.deepEqual(requests, [0, "status", 4, 8, "status", "status"]);
        assert.equal(el("updateHash").textContent, review.sha256);
        assert.match(el("firmwareMessage").textContent, /Verified/);
    }
}
export async function firmwareTest(approvals, source) {
    const modes = [
        "withdraw",
        "already hidden",
        "hidden",
        "last block",
        "lost",
        "abort",
        "lost cancel",
        "stale",
        "wrong request",
        "early review",
        "wrong hash",
        "wrong length",
        "committed",
        "already verifying",
        "already restarting",
        "verification failed",
        "other install",
        "early verification",
        "unexpected receipt",
    ];
    for (const mode of modes) await test(mode, approvals, source);
    console.log("Passed", modes.length, "firmware handoff, cancellation, receipt and no-replay checks.");
}

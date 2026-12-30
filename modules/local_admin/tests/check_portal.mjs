// Run the temporary admin page's real handlers with a controlled clock.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const nodes = new Map();
function element(id) {
    if (!nodes.has(id))
        nodes.set(id, {
            hidden: true,
            classList: { toggle() {} },
            setAttribute() {},
            querySelector: (selector) => element(id + selector),
        });
    return nodes.get(id);
}

let now = 0,
    limit,
    pending,
    opened = 0;
const calls = [];
const code = readFileSync(new URL("../web/webmin.js", import.meta.url), "utf8");
const page = runInNewContext(code + "\n({tick, authorized: () => !!session})", {
    document: { body: { dataset: { seconds: "60" } }, getElementById: element },
    performance: { now: () => now },
    TextEncoder,
    setInterval() {},
    clearInterval() {},
    dialPreview: () => ({ close() {} }),
    settingsEditor: () => ({
        close() {},
        open() {
            ++opened;
        },
    }),
    AbortSignal: {
        timeout(ms) {
            assert.equal(ms, 6000);
            limit = new AbortController();
            return limit.signal;
        },
    },
    async fetch(path, { signal }) {
        assert.equal(signal, limit.signal);
        calls.push(path);
        const reply = Promise.withResolvers();
        pending = reply;
        signal.addEventListener("abort", () => reply.reject(Error("timeout")), { once: true });
        return { ok: true, json: () => reply.promise };
    },
});

function login() {
    element("password").value = "fixture";
    return element("login").onsubmit({ preventDefault() {} });
}
const request = login();
limit.abort();
await request;
assert.equal(element("loginbutton").disabled, false);
assert.equal(element("password").value, "");
assert.equal(page.authorized(), false);
const retry = login();
pending.resolve({ session: "example", grant: "one" });
await retry;
assert.ok(page.authorized());
const edit = element("editDisplay").onclick();
limit.abort();
await edit;
assert.equal(element("editChoices").hidden, false);
assert.equal(opened, 0);
const late = element("editDisplay").onclick();
now = 61000;
page.tick();
pending.resolve({});
await late;
assert.equal(opened, 0);
assert.equal(page.authorized(), false);
assert.deepEqual(calls, ["/api/session", "/api/session", "/api/display", "/api/display"]);
console.log("Stalled admin sign-in and settings, fresh sign-in and expiry during a read passed.");

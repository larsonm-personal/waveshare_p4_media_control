// Exercise the real Webmin event handlers. Only DOM layout, artwork and
// the requests are doubles here. The P4 replay verifies the actual bytes.
import assert from "node:assert/strict";
import { runInNewContext } from "node:vm";

export async function handsetDialog(source) {
    const posts = [];
    const nodes = new Map();
    const idle = () => {};
    const el = (name) => {
        if (!nodes.has(name))
            nodes.set(name, {
                replaceChildren: idle,
                add: idle,
                querySelector: () => null,
                showModal() {
                    this.open = true;
                },
                close() {
                    this.open = false;
                },
            });
        return nodes.get(name);
    };
    let callbacks, reply, toast, notify;
    const loading = Promise.withResolvers();
    let downloads = 0,
        draws = 0;
    const install = runInNewContext(source + "\nsetupHandsets", {
        document: { querySelectorAll: () => [], addEventListener: idle },
        window: { addEventListener: idle },
        Option: class {},
        el,
        show: idle,
        report: idle,
        setTimeout: idle,
        clearTimeout: idle,
        write: (name, text) => {
            if (name === "handsetToast") toast = text;
        },
        remoteViewport(...args) {
            callbacks = args.at(-1);
            return { reset: idle, restore: idle, capture: idle };
        },
        RemoteFace: {
            draw: () => {
                ++draws;
            },
            add: idle,
            select: idle,
        },
        api: async () => {
            ++downloads;
            return loading.promise;
        },
        sendInput: async (input, update) => {
            notify = update;
            posts.push({ ...input });
            return reply ? reply.promise : "Accepted";
        },
    });
    const present = install(idle);
    const frame = (version, revision = "a") => ({ version, handsets: { revision, roles: ["tv"] } });
    const key = { x: 240, y: 518 };
    await present(frame("1"));
    el("handsetDevice").value = "tv";
    const first = el("openHandsets").onclick();
    assert.ok(el("handsetDialog").open);
    assert.equal(el("handsetDevice").disabled, true);
    el("closeHandsets").onclick();
    assert.ok(!el("handsetDialog").open);
    const again = el("openHandsets").onclick();
    loading.resolve({ revision: "a", profiles: { tv: { name: "TV", buttons: [] } } });
    await Promise.all([first, again]);
    assert.equal(downloads, 1);
    assert.equal(draws, 1);
    assert.equal(el("handsetDevice").disabled, false);
    assert.ok(el("handsetDialog").open);
    callbacks.press({});
    callbacks.cancel();
    await callbacks.release(key);
    callbacks.press({});
    await present(frame("2"));
    await callbacks.release(key);
    assert.match(toast, /Room changed/);
    assert.equal(posts.length, 0);
    callbacks.press({});
    reply = Promise.withResolvers();
    const late = callbacks.release(key);
    await callbacks.release(key);
    assert.equal(posts.length, 1);
    callbacks.press({});
    reply.resolve("Stale response");
    await late;
    assert.notEqual(toast, "Stale response");
    reply = null;
    await callbacks.release(key);
    await callbacks.release(key);
    notify("Sending key...", false);
    assert.equal(toast, "Sending key...");
    notify("Check the device", true);
    assert.equal(toast, "Check the device");
    assert.deepEqual(posts, Array(2).fill({ handset: "tv", version: "2", revision: "a", ...key }));
    callbacks.press({});
    await present(frame("3", "b"));
    notify("Late key", true);
    assert.notEqual(toast, "Late key");
    assert.equal(el("handsetDialog").open, false);
    await callbacks.release(key);
    assert.equal(posts.length, 2);
}

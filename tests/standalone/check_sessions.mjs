// Windows only. Use disposable profiles, including a second, empty one
// for replay. This test does not need an SDK, guest image or real login.
import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdtempSync, readFileSync, writeFileSync, rmSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { WebSocket } from "../../third_party/web/network.mjs";
import { panel } from "../../desktop/firmware/host/panel.mjs";
import { sessions } from "../../desktop/firmware/host/sessions.mjs";
import { equipment } from "../../desktop/firmware/host/equipment.mjs";
import { rehearsal } from "../../desktop/firmware/host/rehearsal.mjs";
import { replay } from "../../desktop/firmware/host/script.mjs";

async function denyLiveImport(script) {
    const received = [];
    const live = await panel(
        0,
        (event) => received.push(event.type),
        async () => {},
        false,
    );
    const client = new WebSocket("ws://" + live.address + "/panel", { origin: "http://" + live.address });
    try {
        const signal = AbortSignal.timeout(3000);
        await once(client, "open", { signal });
        const reply = once(client, "message", { signal });
        client.send(JSON.stringify({ type: "session", action: "replay", script }));
        assert.match(JSON.parse((await reply)[0]).error, /Virtual room only/);
        assert.ok(!received.includes("session"));
    } finally {
        client.terminate();
        live.close();
    }
}
const previous = process.env.LOCALAPPDATA;
const folder = mkdtempSync(join(tmpdir(), "puck-save-"));
const image = join(folder, "fixture.bin");
process.env.LOCALAPPDATA = folder;
writeFileSync(image, "test firmware");
const time = rehearsal(() => {});
let d, restored;
try {
    const store = sessions(image);
    const name = "private-household";
    d = await equipment(time, () => {});
    time.clock("pause");
    time.elapsed(0);
    d.configure("tvToDenon", true);
    d.press("tv", "power");
    assert.throws(() => d.checkpoint());
    await assert.rejects(time.boundary(() => {}));
    time.elapsed(220);
    assert.ok(d.observation([220, "event", "denon", "mode", "Auto", false]));
    assert.ok(d.observation([220, "event", "denon", "dynamicVolume", 0, false]));
    assert.ok(!d.observation([220, "event", "denon", "mode", "other", false]));
    d.fault("cast", "move");
    d.fault("assistant", "switch.sofa_a");
    d.fault("denon", "lose");
    d.fault("heos", "reboot", 500);
    d.fault("tv", "replace");
    time.elapsed(2500);
    d.press("assistant", "switch.rack_a");
    d.press("cast", "play");
    time.elapsed(370);
    d.press("cast", "pause");
    time.record("dial", "touch", [444, 123]);
    const secret = d.setup("token").token;
    const flash = {
        nvs: Buffer.alloc(0x14000),
        remotes: Buffer.alloc(256 * 1024),
        drive: new Map([["room.jsonc", Buffer.from("private-usb")]]),
    };
    const data = { flash, clock: time.snapshot(), peers: d.checkpoint() };
    assert.throws(() => store.save("../ESP-EMU/controller", data));
    assert.throws(() => store.save(name, { ...data, flash: { ...flash, drive: new Map() } }));
    store.save(name, data);
    const path = join(folder, "MediaPuck", "VirtualRooms", "room-" + name + ".dpapi");
    const complete = readFileSync(path);
    assert.ok(!complete.includes(secret) && !complete.includes("private-usb"));
    // Interrupted overwrite left a short temporary file. Only the previous
    // complete replacement is eligible, even after reopening the store.
    writeFileSync(path + ".1234.tmp", complete.subarray(0, 80));
    assert.deepEqual(sessions(image).list(), [name]);
    const saved = sessions(image).load(name);
    assert.deepEqual(saved.flash, flash);
    writeFileSync(join(folder, "MediaPuck", "VirtualRooms", "room-swapped.dpapi"), complete);
    assert.throws(() => store.load("swapped"));
    assert.throws(() => store.save(name, { ...data, peers: { ...data.peers, keys: [] } }));
    const clock = rehearsal(() => {}, saved.clock.seed, saved.clock);
    restored = await equipment(clock, () => {}, saved.peers);
    assert.equal(restored.setup("token").token, secret);
    assert.deepEqual(restored.snapshot().faults, d.snapshot().faults);
    assert.deepEqual(restored.script(), d.script());
    assert.equal(restored.checkpoint().mode, "Auto");
    assert.equal(restored.checkpoint().dynamicVolume, 0);
    clock.close();
    writeFileSync(image, "different firmware");
    assert.throws(() => sessions(image).load(name));
    writeFileSync(image, "test firmware");
    writeFileSync(path, complete.subarray(0, 80));
    assert.throws(() => store.load(name));
    const script = JSON.parse(JSON.stringify(d.script()));
    const text = JSON.stringify(script);
    for (const privateText of [
        secret,
        name,
        "private-usb",
        "192.0.",
        "touch",
        "pfx",
        "approved",
        "token",
        "credential",
    ])
        assert.ok(!text.includes(privateText));
    const empty = join(folder, "empty");
    mkdirSync(empty);
    process.env.LOCALAPPDATA = empty;
    assert.deepEqual(sessions(image).list(), []);
    assert.deepEqual(await replay(script), script);
    await assert.rejects(replay({ ...script, fixture: "live" }));
    await assert.rejects(replay({ ...script, actions: [[0, "press", "tv", "constructor"]] }));
    await assert.rejects(replay({ ...script, assertions: {} }));
    await denyLiveImport(script);
    for (let i = 0; i < 513; i++) d.press("denon", "mute");
    assert.throws(() => d.script(), "A truncated script must never be exported");
    console.log(
        "Interrupted save, incomplete data, different firmware, private peer restore, clean replay and live rejection passed.",
    );
} finally {
    time.close();
    await d?.close();
    await restored?.close();
    if (previous === undefined) delete process.env.LOCALAPPDATA;
    else process.env.LOCALAPPDATA = previous;
    rmSync(folder, { recursive: true, force: true });
}

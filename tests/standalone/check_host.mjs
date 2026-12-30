// Windows-only smoke check of the protected virtual flash and USB medium.
// TCP is restricted to a documentation subnet. No Wi-Fi or household data.
import "./check_usb.mjs";
import assert from "node:assert/strict";
import { Worker } from "node:worker_threads";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { request } from "node:https";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync, unlinkSync } from "node:fs";
import { exchange } from "../../desktop/firmware/host/usb.mjs";
import { subnet } from "../../desktop/firmware/host/lan.mjs";
import { source, watchImage } from "../../desktop/firmware/host/watch.mjs";

const [folder, image] = process.argv.slice(2);
const path = mkdtempSync(join(tmpdir(), "puck-board-"));
const station = { ip: "192.0.2.2", prefix: 24, ssid: "Only this test", bars: 4 };
const options = { folder, image, station, path: join(path, "controller.dpapi") };
let board,
    frames = 0;
async function boot(restore) {
    const worker = new Worker(new URL("../../desktop/firmware/host/board.mjs", import.meta.url), {
        workerData: { ...options, restore },
    });
    board = worker;
    worker.postMessage({ type: "monitor", active: true });
    return new Promise((resolve, reject) => {
        const timeout = setTimeout(() => reject(Error("Board did not start")), 45000);
        worker.on("message", (data) => {
            if (data.type === "screen") {
                assert.equal(data.pixels.length, 2 * 466 * 466);
                ++frames;
            }
            if (data.type === "boot") {
                clearTimeout(timeout);
                if (!data.port) reject(Error("Webmin did not start"));
                else resolve(data.port);
            }
        });
        worker.on("error", reject);
    });
}
function check(port) {
    return new Promise((resolve, reject) => {
        const req = request(
            {
                host: "127.0.0.1",
                port,
                headers: { Host: station.ip + ":18443", "X-Puck": "1" },
                agent: false,
                path: "/api/state",
                rejectUnauthorized: false,
                timeout: 12000,
            },
            (res) => {
                assert.equal(res.statusCode, 401);
                const { fingerprint256 } = res.socket.getPeerCertificate();
                res.resume();
                res.on("end", () => resolve(fingerprint256));
            },
        );
        req.on("timeout", () => req.destroy(new Error("No Webmin response")));
        req.on("error", reject);
        req.end();
    });
}
try {
    assert.equal(subnet(station).allowed("192.0.2.131"), true);
    assert.equal(subnet(station).allowed("192.0.3.1"), false);
    for (const name of [
        "app/product/build.rs",
        "app/profiles/src/subscription.rs",
        "app/equipment/src/drivers/assistant.rs",
        "app/storage/build.rs",
        "app/storage/src/wheel/activation.rs",
        "app/update/src/stream.rs",
        "app/config/build.rs",
        "app/config/build_support/setup.rs",
        "app/controller/src/live/dial.rs",
        "app/room/src/run.rs",
        "app/sim/Cargo.toml",
        "app/policy/src/routing.rs",
        "libs/item/src/lib.rs",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "bridge/graphics.c",
        "bridge/generate.py",
        "bridge/cargo.cmake",
        "build_info.cmake",
    ])
        assert.ok(source(name, "rust"), name);
    for (const name of [
        "target/release/build/header.h",
        "libs/item/target/generated.rs",
        "app/product/tests/bad.rs",
        "tools/src/bin/puck_config.rs",
        "desktop/src/lib.rs",
        "app/sim/src/dial.rs",
        "app\\sim\\src\\dial.rs",
        "build-live/generated.rs",
    ])
        assert.ok(!source(name, "rust"), name);
    assert.ok(!source("build-live/room.rs"));
    const testImage = join(path, "test.bin");
    let boots = 0;
    writeFileSync(testImage, "first");
    const update = watchImage(testImage, () => ++boots);
    writeFileSync(testImage, "first");
    assert.equal(await update(), false);
    writeFileSync(testImage, "other");
    assert.equal(await update(), true);
    assert.equal(await update(), false);
    assert.equal(boots, 1, "Repeated image events should not restart the puck");
    unlinkSync(testImage);
    const first = await check(await boot());
    assert.ok(first && frames);
    const read = () => exchange(board, { action: "read" });
    const { files, version, repairs } = await read();
    assert.deepEqual(repairs, []);
    const drive = new Map(files);
    const handsets = files.filter(([name]) => name.startsWith("remotes/"));
    assert.equal(handsets.length, 12);
    for (const [name, data] of handsets) {
        assert.match(name, /^remotes\/[a-z0-9_-]+\/(face\.svg|profile\.jsonc)$/);
        const source = new URL("../../modules/image_remote/profiles/" + name.slice(8), import.meta.url);
        assert.ok(readFileSync(source).equals(Buffer.from(data, "base64")), name);
    }
    assert.ok(drive.has("room.jsonc"));
    assert.deepEqual(readdirSync(path), ["controller.dpapi"]);
    const original = Buffer.from(drive.get("room.jsonc"), "base64");
    assert.ok(!readFileSync(options.path).includes(original));
    const change = (files) => exchange(board, { action: "write", version, files });
    assert.ok((await change([["../escape", ""]])).error);
    assert.ok((await change([["room.template.jsonc", ""]])).error);
    assert.ok((await change([["remotes/new/face.svg", ""]])).error);
    assert.equal((await read()).version, version);
    const edit = Buffer.concat([Buffer.from("// user edit\n"), original]).toString("base64");
    const pair = handsets
        .filter(([name]) => name.startsWith("remotes/shield-2019/"))
        .map(([name, data]) => [
            name.replace("shield-2019", "private"),
            name.endsWith(".svg")
                ? data
                : Buffer.from(
                      Buffer.from(data, "base64").toString().replace("shield-2019", "private"),
                  ).toString("base64"),
        ]);
    const map = "remotes/shield-2019/profile.jsonc";
    const face = "remotes/shield-2019/face.svg";
    const damaged = Buffer.from("broken").toString("base64");
    assert.deepEqual(await change([["room.jsonc", edit], ...pair, [map, damaged], [face, damaged]]), {
        saved: true,
    });
    await board.terminate();
    assert.equal(await check(await boot()), first);
    const again = await read();
    assert.deepEqual(again.repairs, ["shield-2019"]);
    const opened = new Map(again.files);
    assert.equal(opened.get(map), damaged);
    assert.equal(opened.get(face), damaged);
    assert.equal(opened.get("room.jsonc"), edit);
    for (const [name, data] of pair) assert.equal(opened.get(name), data);
    assert.ok((await change([["room.jsonc", ""]])).error);
    const restore = (id, version) => exchange(board, { action: "restore", version, id });
    assert.ok((await restore("private", again.version)).error);
    assert.ok((await restore("shield-2019", version)).error);
    const request = await restore("shield-2019", again.version);
    assert.equal(request.restore, "shield-2019");
    await board.terminate();
    assert.equal(await check(await boot(request.restore)), first);
    const repaired = await read();
    assert.deepEqual(repaired.repairs, []);
    const final = new Map(repaired.files);
    assert.equal(final.size, opened.size);
    for (const [name, bytes] of opened)
        assert.equal(final.get(name), name === map || name === face ? drive.get(name) : bytes, name);
    console.log("Restored only the damaged stock pair from firmware. Private files and room edits survived.");
    assert.deepEqual(readdirSync(path), ["controller.dpapi"]);
    console.log(
        "One protected snapshot retained the P4 identity, six factory pairs, a private handset and edits.",
    );
} finally {
    await board?.terminate();
    rmSync(path, { recursive: true, force: true });
}

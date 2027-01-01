// Sign, stage, verify and boot on the same virtual flash. The cable
// carries packets, storage and touch reports. Only the P4 makes decisions.
import { strict as assert } from "node:assert";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import path from "node:path";
import { openRoom, password } from "./board.mjs";

const [folder, image] = process.argv.slice(2);
const read = (file) => readFile(path.join(path.dirname(image), file));
const initial = await read("trial-1.0.0.bin");
const next = await read("trial-1.1.0.bin");
const other = await read("other-key.bin");
const room = await openRoom(folder, image);
const { board, api } = room;
board.allowRestart = true;
const firmware = (form, status) => api("firmware", form, status);
const details = () => firmware({ action: "open" });
const unlock = async () => {
    await room.advance(1100);
    await api("allow-pairing", { allow: true, password });
};
async function login() {
    await room.advance(1100);
    await room.until(() => board.ready && board.serial.includes("Webmin ready"), "live HTTPS");
    await api("login", { password });
    await unlock();
}
async function tap(accept) {
    board.pointer({ x: accept ? 316 : 150, y: 350 });
    board.pointer(null);
    await room.advance(490);
}

const binary = (bytes, transfer, offset) =>
    room.http("/api/firmware-image", bytes, {
        "X-Puck-Transfer": transfer,
        "X-Puck-Offset": String(offset),
    });
let sequence = 0;
const hash = (data) => createHash("sha256").update(data).digest("hex");
async function grant(data, check) {
    const request = "localUpdateTest" + ++sequence;
    const size = data.length;
    const result = await firmware({ action: "begin", request, size, sha256: hash(data) });
    assert.equal(result.state, "waiting");
    assert.match(result.code, /^[0-9]{6}$/);
    const status = (expected) => firmware({ action: "status", request }, expected);
    if (check) await check(request);
    await tap(true);
    const ready = await status();
    assert.equal(ready.state, "ready");
    assert.equal(ready.offset, 0);
    assert.equal(ready.block, 65536);
    const { block, transfer } = ready;
    return {
        request,
        status,
        transfer,
        block,
        async write(data, offset = 0, code = 200) {
            const response = await binary(
                data.subarray(offset, Math.min(offset + block, size)),
                transfer,
                offset,
            );
            assert.equal(response.status, code, JSON.stringify(response.content));
            return response.content;
        },
        cancel: () => firmware({ action: "cancel", request }),
    };
}

async function stage(data) {
    const downgrade = data === initial;
    const upload = await grant(data);
    const started = room.chip.emulated_us();
    let offset = 0;
    for (;;) {
        const reply = await upload.write(data, offset);
        offset += Math.min(upload.block, data.length - offset);
        if (offset === data.length) break;
        assert.equal(reply.state, "ready", JSON.stringify(reply));
        assert.equal(reply.offset, offset);
        if (offset % (1024 * 1024) === 0)
            console.log(
                "Received",
                offset,
                "after",
                Math.round((room.chip.emulated_us() - started) / 1000),
                "guest ms",
            );
    }
    // Discard the final reply. Reconcile through status alone.
    const result = await upload.status();
    assert.equal(result.state, "review", JSON.stringify(result));
    assert.equal(result.review.kind, downgrade ? "Downgrade" : "Update");
    assert.equal(result.review.verification, "pending");
    assert.equal(result.review.sha256, createHash("sha256").update(data).digest("hex"));
    assert.equal(result.review.current.version, downgrade ? "1.1.0" : "1.0.0");
    assert.equal(result.review.proposed.version, downgrade ? "1.0.0" : "1.1.0");
    await upload.write(data, 0, 409);
    return upload;
}

async function verify() {
    await room.until(() => board.serial.includes("Webmin ready"), "initial boot");
    assert.match(board.serial, /OTA boot 1\.0\.0 \w+ ota_0 pending=0/);
    assert.equal((await binary(Buffer.from([1]), "no", 0)).status, 401);
    await api("login", { password });
    await firmware({ action: "open" }, 403);
    await unlock();
    const current = await details();
    assert.equal(current.profile, "live-trial");
    assert.equal(current.current.version, "1.0.0");
    assert.equal(current.slot, "ota_0");
    for (const size of [0, current.min - 1, current.max + 1])
        await firmware({ action: "begin", request: "invalidFirmware", size, sha256: hash(next) }, 400);
    for (const sha256 of [undefined, "", "a".repeat(63), "z".repeat(64), "a".repeat(65)])
        await firmware({ action: "begin", request: "invalidFirmware", size: next.length, sha256 }, 400);

    const second = room.browser();
    await room.advance(1100);
    await second("login", { password });
    await room.advance(1100);
    const upload = await grant(next, async (request) => {
        const state = await api("state");
        await api("input", { version: state.dial.version, gesture: "touch 316 350 316 350" }, 409);
        await api("configuration", { action: "open", section: "room" }, 409);
        await second("firmware", { action: "status", request }, 403);
        await second("allow-pairing", { allow: true, password }, 409);
        assert.equal((await binary(next.subarray(0, 20), "bad", 0)).status, 409);
        await firmware({ action: "cancel", request: "someoneElse00" }, 409);
    });
    // The active transfer is authorized. Leave just the final bytes of
    // a block unsent. It must not advance the P4 writer or close Webmin.
    const interrupted = await room.http("/api/firmware-image", next.subarray(0, upload.block - 8), {
        "X-Puck-Transfer": upload.transfer,
        "X-Puck-Offset": "0",
        "content-length": upload.block,
    });
    assert.equal(interrupted.status, 400);
    assert.equal(interrupted.headers.connection, "close");
    assert.equal(interrupted.content.error, "Incomplete firmware block.");
    assert.equal((await upload.status()).offset, 0);
    await upload.write(next, upload.block, 409);
    await upload.write(next.subarray(0, 40), 0, 409);
    // Four short gaps exceed the ordinary request budget. An authorized
    // block has its own window and must advance the offset exactly once.
    const start = room.chip.emulated_us();
    const complete = await room.http(
        "/api/firmware-image",
        next.subarray(0, upload.block),
        {
            "X-Puck-Transfer": upload.transfer,
            "X-Puck-Offset": "0",
        },
        undefined,
        async (req, bytes) => {
            for (let i = 0; i < 4; i++) {
                req.write(bytes.subarray(i * 8192, (i + 1) * 8192));
                await room.advance(1200);
            }
            req.end(bytes.subarray(32768));
        },
    );
    const elapsed = room.chip.emulated_us() - start;
    assert.equal(complete.status, 200);
    assert.equal(complete.content.offset, upload.block);
    assert.ok(elapsed >= 4800000 && elapsed < 25000000);
    console.log("First block after incomplete request, guest us", elapsed);
    await upload.write(next, 0, 409);
    if (process.argv.includes("--first-block")) {
        assert.equal((await upload.status()).offset, upload.block);
        await upload.cancel();
        return;
    }
    await api("logout", {});
    await login();
    await upload.status(409);
    await upload.write(next, upload.block, 409);
    assert.equal((await details()).slot, "ota_0");
    console.log("Passed signed session, ownership, interrupted block, ordering and logout during staging.");

    const cancelled = await grant(next);
    await cancelled.write(next);
    await tap(false);
    assert.equal((await cancelled.status()).state, "cancelled");
    const again = await grant(next);
    await cancelled.write(next, 0, 409);
    assert.equal((await again.cancel()).state, "cancelled");
    // A valid release header is enough to stage a single block. Flip
    // one later byte after permission and check that no review is offered.
    const swapped = Buffer.from(next.subarray(0, 65536));
    const file = await grant(swapped);
    swapped[32000] ^= 1;
    const mismatch = await file.write(swapped);
    assert.equal(mismatch.state, "failed");
    assert.equal(mismatch.detail, "File changed during upload");
    assert.equal((await file.status()).state, "failed");
    await file.write(swapped, 0, 409);
    await room.advance(10400);
    assert.equal((await details()).slot, "ota_0");
    console.log("A changed file failed before install review. Running slot unchanged.");
    const wrong = Buffer.from(next);
    wrong.fill(0, 336, 352);
    wrong.write("board", 336);
    for (const [data, reason] of [
        [wrong, "Wrong firmware profile"],
        [initial, "Already installed"],
    ]) {
        const u = await grant(data);
        const rejected = await u.write(data);
        assert.equal(rejected.state, "failed");
        assert.equal(rejected.detail, reason);
        await u.write(data, 0, 409);
        await room.advance(10400);
    }
    console.log("Passed incomplete upload cancellation, mismatched profile and duplicate rejection.");

    const rejected = await stage(other);
    await tap(true);
    let state;
    for (let i = 0; i < 50; ++i) {
        state = await rejected.status();
        if (state.state !== "verifying") break;
        await room.advance(250);
    }
    assert.equal(state.state, "failed", JSON.stringify(state));
    assert.match(state.detail, /Verification failed/);
    await room.advance(10400);
    assert.equal((await details()).slot, "ota_0");
    console.log("Passed rejection of an image signed by another test key.");
    await unlock();
    const staged = await stage(next);
    await tap(false);
    assert.equal((await staged.status()).state, "cancelled");
    assert.equal((await details()).current.version, "1.0.0");
    console.log("Passed local cancellation after review.");
    await unlock();
    // Carry a real local edit and an unfinished checklist through both
    // reboots. Comparing factory settings alone would miss a silent reset.
    const config = (form) => api("configuration", form);
    const display = await config({ action: "open", section: "display" });
    const request = "editBeforeUpdate";
    const dark = display.data.dark_after_seconds === 120 ? 180 : 120;
    const offer = await config({
        action: "review",
        section: "display",
        revision: display.revision,
        request,
        draft: JSON.stringify({ ...display.data, dark_after_seconds: dark }),
    });
    assert.equal(offer.state, "waiting");
    await tap(true);
    assert.equal((await config({ action: "status", request })).state, "saved");
    const selected = { denon: true, tv: false, shield: true, home_assistant: false };
    await api("guide", { action: "plan", selected, revision: (await api("state")).guide.revision });
    const before = await config({ action: "open", section: "backup" });
    const fingerprint = room.fingerprint;
    async function retained() {
        const persisted = await config({ action: "open", section: "display" });
        assert.equal(persisted.data.dark_after_seconds, dark);
        const { guide } = await api("state");
        assert.equal(guide.mode, "resume");
        assert.deepEqual(guide.selected, selected);
        assert.equal(room.fingerprint, fingerprint);
        assert.deepEqual((await config({ action: "open", section: "backup" })).data, before.data);
    }
    await stage(next);
    await tap(true);
    await room.until(() => board.serial.includes("OTA reset"), "installation", 25000);
    await room.until(() => board.serial.includes("OTA confirmed ota_1"), "startup checks", 20000);
    assert.match(board.serial, /OTA boot 1\.1\.0 \w+ ota_1 pending=1/);
    await firmware({ action: "open" }, 401);
    await login();
    const installed = await details();
    assert.equal(installed.current.version, "1.1.0");
    assert.equal(installed.slot, "ota_1");
    await retained();
    console.log("Passed signed live update, restart, startup confirmation, login and configuration.");
    // Return to the old version, but interrupt it during the unconfirmed
    // boot. The bootloader should select the last confirmed slot again.
    await stage(initial);
    await tap(true);
    await room.until(
        () => /OTA boot 1\.0\.0 \w+ ota_0 pending=1/.test(board.serial),
        "pending downgrade",
        25000,
    );
    board.powerCycle();
    await room.until(() => board.serial.includes("Webmin ready"), "rollback", 20000);
    assert.match(board.serial, /OTA boot 1\.1\.0 \w+ ota_1 pending=0/);
    await login();
    assert.equal((await details()).current.version, "1.1.0");
    await retained();
    console.log("Passed interrupted first boot and return to the confirmed image.");
}

try {
    await verify();
} catch (error) {
    console.error(board.serial.slice(-3800));
    throw error;
} finally {
    await room.stop();
}
process.exit(0);

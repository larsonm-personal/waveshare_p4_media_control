// Time the live driver's own poll. Only the timeout case includes a
// concurrent page change and a Webmin read to verify the new page.
import assert from "node:assert/strict";
import { openRoom, password } from "../board.mjs";
import { inspect } from "../outage.mjs";
import { receiver } from "../receiver.mjs";

function fullReply(xml) {
    // Reproduce BOARD-03c (rust/app/product/src/receiver/fixture.rs).
    // The real audio and HDMI fields follow the extra parameters.
    const bytes = 32 * 1024;
    let extra = "";
    for (let i = 0; i < 240; ++i) {
        extra += '<param name="extra' + i + '">' + "x".repeat(96) + "</param>";
    }
    const body = xml.replace("<param", extra.padEnd(bytes - Buffer.byteLength(xml)) + "<param");
    assert.equal(Buffer.byteLength(body), bytes);
    return body;
}

const [folder, image] = process.argv.slice(2);
const denon = await receiver();
const { state } = denon;
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? denon.target : undefined),
});
const { board, api, until } = room;

function pool([before, largestBefore, low, after, largestAfter]) {
    assert.ok(before >= largestBefore && largestBefore > 0);
    assert.ok(after >= largestAfter && largestAfter > 0);
    assert.ok(low > 0 && low <= Math.min(before, after));
    return { before, largestBefore, low, peakDrop: before - low, after, largestAfter };
}

async function poll(id, label, silent = false) {
    const offset = board.serial.length;
    const reads = state.reads;
    const models = state.identifications;
    const diagnostics = state.diagnostics;
    const line = () => /Trial poll ([^\r\n]+)[\r\n]/.exec(board.serial.slice(offset));
    state.silent = silent;
    room.trial([0, 68, id]);
    await until(() => state.reads > reads, label + " request", 8000);
    if (silent) {
        // Switch pages on the physical dial while the zone request
        // has no reply. Ignore the press highlight at the bottom.
        const middle = () => board.pixels.subarray(233 * 932, 234 * 932);
        const home = Buffer.from(middle());
        const start = room.chip.emulated_us();
        board.pointer({ x: 233, y: 411 });
        board.pointer(null);
        await until(
            () => !board.queue.length && !board.touch.unread && !home.equals(middle()),
            "page redraw",
            750,
        );
        assert.ok(!line(), "page appeared only after the timeout");
        console.log("Touch to changed scanline (guest us)", room.chip.emulated_us() - start);
        assert.equal((await api("dial")).dial.page, "scenes");
        assert.ok(!line(), "page confirmation waited for the timeout");
    }
    await until(line, label + " poll result", 12000);
    const [tag, local, elapsed, zone, signal, ...stats] = line()[1].trim().split(/\s+/);
    assert.equal(Number(tag), id);
    assert.equal(local, "true", "local heap monitor unavailable");
    assert.ok(Number(elapsed) > 0);
    assert.equal(zone, String(!silent));
    assert.equal(signal, String(!silent));
    // A good poll reads the zone before and after diagnostics. On a
    // silent reused socket, read_zone rechecks the model and tries once.
    assert.equal(state.reads - reads, 2, "unexpected main-zone read count");
    if (silent) assert.equal(state.identifications - models, 1);
    assert.equal(state.diagnostics, diagnostics + (silent ? 0 : 1));
    assert.equal(stats.length, 10);
    console.log(
        label,
        JSON.stringify({
            guestUs: Number(elapsed),
            internal: pool(stats.slice(0, 5).map(Number)),
            psram: pool(stats.slice(5).map(Number)),
        }),
    );
}

try {
    await until(() => board.serial.includes("Webmin ready"), "listener", 24000);
    await api("login", { password });
    await room.advance(1100);
    await api("allow-pairing", { allow: true, password });
    await room.operation("denon", { host, model: state.model });
    await inspect(room, "warmup", (v) => v.readings.denon?.signal?.codec === "PCM");
    // Pairing can leave the dial on Network. Establish a known touch target.
    const { version } = (await api("dial")).dial;
    const home = await api("input", { version, page: "home" });
    assert.equal(home.dial.page, "home");
    const original = state.signalXml;
    state.codec = "DTS-HD MA";
    await poll(1, "normal");
    await inspect(room, "new codec", (v) => v.readings.denon?.signal?.codec === state.codec);
    state.codec = "PCM";
    state.signalXml = fullReply(original);
    await poll(2, "32 KiB diagnostics");
    await inspect(room, "full diagnostics", (v) => {
        const signal = v.readings.denon?.signal;
        return signal?.codec === "PCM" && signal.hdr_in === "HDR10" && signal.compression === "Medium";
    });
    await poll(3, "32 KiB repeat");
    await poll(4, "silent zone", true);
    const identifications = state.identifications;
    state.signalXml = original;
    state.db = -48;
    await poll(5, "reconnect");
    assert.ok(state.identifications > identifications, "missing model check");
    await inspect(room, "fresh level", (v) => v.readings.denon?.db === -48);
    assert.deepEqual(state.writes, []);
} finally {
    await room.stop();
    denon.close();
}
process.exit(0);

import { flashLayout } from "../../emulator/recovery.mjs";
// A changed room selection must resolve against the actual files on the ejected volume.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { crc32, inflateSync } from "node:zlib";
import { readFileSync } from "node:fs";
import { openDriveBoard } from "./drive_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap, see, selectDrive, command } = await openDriveBoard(process.argv.slice(2));
board.allowRestart = true;
const nvs = () => Buffer.from(chip.flash_state()).subarray(0x9000, 0x1d000);
const stock = { profile: "panasonic-n2qaya000217", revision: 1, mode: "ip_only" };
const source = (name, id = stock.profile) =>
    readFileSync(
        new URL("../../../../modules/image_remote/profiles/" + id + "/" + name, import.meta.url),
        "utf8",
    );
const start = flashLayout.remotes;
const capacity = 128 * 1024;
const flash = () => Buffer.from(chip.flash_state());
const bank = (bytes, n) => bytes.subarray(start + n * capacity, start + (n + 1) * capacity);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

// Decode the actual RMT2 bytes independently of the firmware's serializer.
function unpack(bytes) {
    const length = bytes.readUInt32LE();
    assert.ok(length <= capacity - 4);
    bytes = bytes.subarray(4, 4 + length);
    assert.equal(bytes.toString("ascii", 0, 4), "RMT2");
    const result = {};
    let at = 20;
    for (const [i, role] of ["receiver", "tv", "disc", "shield"].entries()) {
        const size = bytes.readUInt32LE(4 + i * 4);
        if (!size) continue;
        assert.ok(at + size <= capacity);
        const pair = inflateSync(bytes.subarray(at + 4, at + size));
        assert.equal(pair.length, bytes.readUInt32LE(at));
        const split = 4 + pair.readUInt32LE(0);
        const doc = JSON.parse(pair.toString("utf8", 4, split));
        const svg = pair.subarray(split);
        assert.equal(doc.device, role);
        assert.equal(digest(svg), doc.image.sha256);
        result[role] = { doc, svg: svg.toString("utf8") };
        at += size;
    }
    assert.equal(at, bytes.length);
    return result;
}

function boot(bytes, expected) {
    chip.load_firmware(bytes);
    board.powerCycle();
    see(/OTA state menu/);
    assert.match(board.serial, new RegExp("Remote pack active " + expected + "\\b"));
    return unpack(bank(flash(), expected));
}

// Optional second firmware build. Replace only the app and boot files in
// a snapshot. Keep the approved NVS record and both banks exactly as written.
function verifyLive(bytes, expected) {
    const liveImage = readFileSync(process.argv[5]);
    const installed = Buffer.from(bytes);
    liveImage.copy(installed, 0, 0, 0x9000);
    liveImage.copy(installed, 0x1d000, 0x1d000);
    chip.load_firmware(installed);
    board.powerCycle();
    see(/PUCK ready media_puck/);
    for (const [role, { doc, svg }] of Object.entries(expected)) {
        board.serial = "";
        command("=" + JSON.stringify({ measure_remote: role }));
        see(/PUCK \{.+\}/);
        const measured = JSON.parse(board.serial.match(/PUCK (\{.+\})/)[1]);
        assert.equal(measured.id, doc.id, role);
        assert.equal(measured.buttons, doc.buttons.length, role);
        assert.equal(measured.svg_crc32, crc32(Buffer.from(svg)), role);
        assert.equal(measured.polygons, doc.buttons.length, role);
    }
}

const profile = "remotes/private/profile.jsonc";
const drawing = "remotes/private/face.svg";
const map = source("profile.jsonc").replace(stock.profile, "private");
const face = source("face.svg");
const live = (name) =>
    JSON.parse(board.serial.match(new RegExp("^OTA doc " + name + "\\.jsonc rw (.+)$", "m"))[1]);

function open() {
    selectDrive();
    return JSON.parse(live("room").replace(/^\/\/.*$/gm, ""));
}
function copy(files) {
    sendFile(chip, Buffer.from(JSON.stringify(files)), "normal", "docs");
    see(/OTA state copied/);
    command("eject");
}
function reject(files, reason) {
    const before = nvs();
    copy(files);
    see(reason);
    assert.doesNotMatch(board.serial, /wheelReview|OTA offer|OTA restart/);
    wait(180);
    tap(233, 337);
    see(/OTA state menu/);
    assert.ok(nvs().equals(before), "Rejected handset changed settings");
}
function review(files, accept) {
    const before = nvs();
    const packs = flash().subarray(start);
    copy(files);
    see(/OTA state wheelReview/);
    assert.ok(flash().subarray(start).equals(packs), "Pack written before approval");
    wait(160);
    assert.ok(nvs().equals(before), "Unexpected write before local approval");
    tap(accept ? 313 : 145, 347);
    see(/OTA state menu/);
    if (accept) assert.match(board.serial, /OTA wheel restored/);
    else {
        assert.ok(nvs().equals(before), "Canceled selection changed settings");
        assert.ok(flash().subarray(start).equals(packs), "Cancel wrote artwork");
    }
}

try {
    const room = open();
    const choose = (disc) => ({
        "room.jsonc": JSON.stringify({ ...room, remotes: { ...room.remotes, disc } }),
    });
    const display = live("display").replace("#77F2CE", "#FF7799");
    assert.ok(display.includes("#FF7799"));
    reject(
        { ...choose({ ...stock, revision: 31 }), "display.jsonc": display },
        /OTA error Check remote layout/,
    );

    for (const choice of [
        room.remotes.shield,
        { ...stock, overrides: { absent: { unavailable: "Unused" } } },
        { ...stock, ir: { destination: "remote.closet", device: "Disc", commands: { absent: "Home" } } },
    ]) {
        assert.deepEqual(open(), room);
        assert.match(live("display"), /#77F2CE/);
        reject(choose(choice), /OTA error Check remote layout/);
    }
    console.log("Wrong revision, role, button override and IR key rejected without a partial save.");

    const input = { action: "receiver.input", value: "BD" };
    const tvInput = { action: "tv.input", value: "HDMI_2" };
    const disc = {
        ...stock,
        profile: "private",
        overrides: { home: { unavailable: "Unused" }, cc: { action: input }, 1: { action: tvInput } },
    };
    const files = choose(disc);
    open();
    reject(files, /OTA error Check profile\.jsonc/);
    open();
    reject({ ...files, [profile]: map }, /OTA error Check face\.svg/);
    open();
    reject({ ...files, [drawing]: face + " " }, /OTA error Drawing mismatch/);
    open();
    reject(
        { ...files, [drawing]: face, [profile]: map.replace("[370,86]", "[-1,86]") },
        /OTA error Check remote layout/,
    );
    open();
    const wrongView = face.replace("0 0 480 1740", "0 0 481 1740");
    const wrongMap = map.replace(digest(face), digest(wrongView));
    reject({ ...files, [profile]: wrongMap, [drawing]: wrongView }, /OTA error Check SVG artwork/);
    open();
    review({ ...files, [profile]: map, [drawing]: face }, false);
    assert.deepEqual(open(), room);
    review(files, true);
    assert.match(board.serial, /Remote pack active 1/);
    const first = flash();
    const original = unpack(bank(first, 1));
    assert.equal(original.disc.doc.id, "private");
    assert.equal(original.disc.doc.buttons.find((key) => key.id === "home").unavailable, "Unused");
    assert.deepEqual(original.disc.doc.buttons.find((key) => key.id === "cc").action, input);
    assert.deepEqual(original.disc.doc.buttons.find((key) => key.id === "1").action, tvInput);
    assert.ok(!original.shield.doc.buttons.some((key) => key.id === "netflix"));
    assert.doesNotMatch(original.shield.svg, /key-netflix|NETFLIX/);
    assert.deepEqual(open().remotes.disc, disc);
    console.log("Private pair, SVG checks, bindings, hidden keys, cancel, approval and reboot passed.");

    // No room edit. The files alone must propose a new pack.
    const customMap = JSON.parse(map.replace(/^\/\/.*$/gm, ""));
    customMap.name = "My player";
    const drawing2 = face.replace("</svg>", "<title>My player</title></svg>");
    customMap.image.sha256 = digest(drawing2);
    review({ [profile]: JSON.stringify(customMap), [drawing]: drawing2 }, true);
    const second = flash();
    assert.match(board.serial, /Remote pack active 0/);
    assert.ok(bank(second, 1).equals(bank(first, 1)));
    const installed = unpack(bank(second, 0));
    assert.equal(installed.disc.doc.name, "My player");
    assert.equal(installed.disc.doc.image.height, 1588);
    assert.equal(installed.disc.svg, original.disc.svg.replace("</svg>", "<title>My player</title></svg>"));
    assert.deepEqual(installed.tv, original.tv);
    // Replay flash at the two boundaries before the settings commit. Both
    // the partially written and complete inactive bank must remain invisible.
    for (const length of [4096, capacity]) {
        const interrupted = Buffer.from(second);
        first.copy(interrupted, 0x9000, 0x9000, 0x1d000);
        bank(interrupted, 0).fill(0xff, length);
        assert.deepEqual(boot(interrupted, 1), original);
        assert.deepEqual(open().remotes.disc, disc);
    }
    assert.deepEqual(boot(second, 0), installed);
    console.log("Source-only edit and power loss before and after the bank switch passed.");

    // Damage during this eject must reject the group. A later independent
    // edit or removal must still work with the folder in that state.
    open();
    reject({ [drawing]: face.slice(0, 40), "display.jsonc": display }, /OTA error Drawing mismatch/);
    open();
    review({ "display.jsonc": display }, true);
    assert.match(board.serial, /Remote pack active 0/);
    assert.ok(flash().subarray(start).equals(second.subarray(start)));
    assert.deepEqual(open().remotes.disc, disc);
    assert.match(live("display"), /#FF7799/);
    reject(choose({ ...disc, hide_tags: [] }), /OTA error Drawing mismatch/);
    open();
    review({ "room.jsonc": JSON.stringify(room) }, true);
    assert.equal(unpack(bank(flash(), 1)).disc, undefined);
    assert.deepEqual(open(), room);
    const all = { ...room.remotes, disc: stock };
    for (const choice of Object.values(all)) choice.hide_tags = [];
    review({ "room.jsonc": JSON.stringify({ ...room, remotes: all }) }, true);
    assert.match(unpack(bank(flash(), 0)).shield.svg, /key-netflix/);
    assert.deepEqual(open().remotes, all);
    console.log("Unrelated edit, damaged source removal and all four equipment choices passed.");
    // Incompressible text keeps each SVG within the per-file limit while
    // the combined payload exceeds the space reserved for a replacement.
    const fill = Array.from({ length: 2000 }, (_, i) =>
        createHash("sha256").update(String(i)).digest("base64"),
    ).join("");
    const oversized = {};
    for (const { profile: id } of [all.tv, all.shield]) {
        const svg = source("face.svg", id);
        const large = svg.replace("</svg>", "<desc>" + fill + "</desc></svg>");
        assert.ok(Buffer.byteLength(large) < 128 * 1024);
        oversized["remotes/" + id + "/face.svg"] = large;
        oversized["remotes/" + id + "/profile.jsonc"] = source("profile.jsonc", id).replace(
            digest(svg),
            digest(large),
        );
    }
    const active = flash();
    reject(oversized, /OTA error Remote pack too large/);
    assert.ok(flash().subarray(start).equals(active.subarray(start)));
    console.log("Oversized pack rejected without touching either bank or settings.");
    if (process.argv[5]) {
        verifyLive(first, original);
        verifyLive(second, installed);
        console.log("Live P4 reader decoded all four drawings and maps from each installed bank.");
    }
} finally {
    chip.free();
}

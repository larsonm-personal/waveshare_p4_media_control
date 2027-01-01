import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { boot } from "../shared/boot.mjs";
import { PuckBoard } from "./board.mjs";

// Use the partition table from this build. An older image or a bad pack must
// never overwrite either app, NVS or the USB volume.
function installRemotes(firmware, path) {
    for (let pos = 0x8000; pos < 0x8c00 && firmware.readUInt16LE(pos) === 0x50aa; pos += 32) {
        const entry = firmware.subarray(pos, pos + 32);
        if (
            entry[2] !== 1 ||
            entry[3] !== 0x40 ||
            entry.toString("ascii", 12, 28).split("\0")[0] !== "remotes"
        )
            continue;
        const offset = entry.readUInt32LE(4);
        const capacity = entry.readUInt32LE(8);
        const data = readFileSync(path);
        if (offset < firmware.length || data.length > capacity || offset + capacity > 32 * 1024 * 1024)
            throw Error("Remote pack does not fit this firmware");
        const flash = Buffer.alloc(offset + data.length, 0xff);
        firmware.copy(flash);
        data.copy(flash, offset);
        return flash;
    }
    throw Error("This firmware has no remote storage");
}

// Headless callers and replay tests use the same ROM, PSRAM and board wiring.
export async function openPuck(folder, image, { peer, remotes, prepare, extraI2c } = {}) {
    const www = resolve(folder, "www");
    const load = (file) => import(pathToFileURL(resolve(www, file)));
    const { initSync, WasmEmulator } = await load("pkg/esp_emu.js");
    const { esp_cosim } = await load("vendor/esp_cosim_pb.js");
    const { unpackFrame } = await load("cosim.js");
    initSync({ module: readFileSync(resolve(www, "pkg/esp_emu_bg.wasm")) });
    const firmware = readFileSync(image);
    const imageBytes = remotes ? installRemotes(firmware, remotes) : firmware;
    const chip = boot(WasmEmulator, prepare ? prepare(imageBytes) : imageBytes);
    const board = new PuckBoard(chip, esp_cosim.v1, unpackFrame, peer?.(chip), extraI2c);
    return { chip, board };
}

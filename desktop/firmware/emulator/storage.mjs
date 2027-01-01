import { flashLayout } from "./recovery.mjs";
// The firmware sees a byte-for-byte image of the virtual USB files at boot.
// It alone interprets the files and sends changes back over the virtual cable.
import { randomBytes } from "node:crypto";

const seedBytes = 48;
const capacity = 2 * 1024 * 1024;
// Reserve the rest of the boot block for station information and entropy.
export const usbCapacity = capacity - 4096;
const size = 32 * 1024 * 1024;
const nvs = { offset: 0x9000, bytes: 0x14000 };
const remotes = { offset: flashLayout.remotes, bytes: 256 * 1024 };

function field(data) {
    const bytes = Buffer.from(data);
    const word = Buffer.alloc(4);
    word.writeUInt32LE(bytes.length);
    return Buffer.concat([word, bytes]);
}

function files(bytes) {
    let at = 0;
    function next() {
        const length = bytes.readUInt32LE(at);
        at += 4;
        const end = at + length;
        if (end > bytes.length) throw new Error("Incomplete virtual disk transfer");
        const data = bytes.subarray(at, end);
        at = end;
        return data;
    }
    const changed = new Map();
    while (at < bytes.length) {
        const name = next().toString();
        changed.set(name, next());
    }
    return changed;
}

export function storage({ station, entropy = randomBytes(20), drive = new Map(), saved, write, save }) {
    let seedOffset;
    return {
        prepare(firmware) {
            const image = Buffer.alloc(size, 0xff);
            firmware.copy(image);
            for (const [key, part] of Object.entries({ nvs, remotes })) {
                if (!saved?.[key]) continue;
                if (saved[key].length !== part.bytes) throw new Error("Invalid flash backing");
                image.set(saved[key], part.offset);
            }
            const network = field(JSON.stringify(station));
            const data = [network, field(randomBytes(seedBytes)), field(entropy)];
            for (const [name, bytes] of drive) data.push(field(name), field(bytes));
            const block = field(Buffer.concat(data));
            if (block.length > capacity || firmware.length > size - capacity)
                throw new Error("Virtual drive is too large");
            block.copy(image, size - capacity);
            // Skip the block length, the station record and the seed length.
            seedOffset = size - capacity + 4 + network.length + 4;
            return image;
        },
        restart(chip) {
            // Unlike real hardware, a reset replays the virtual random
            // source. Refresh only that field, leaving the flash contents,
            // first-login fixture and attached USB files intact.
            const flash = chip.flash_state();
            if (seedOffset === undefined || flash.length !== size)
                throw new Error("Missing virtual boot data");
            flash.set(randomBytes(seedBytes), seedOffset);
            chip.load_firmware(flash);
        },
        transfer(chip, address, count) {
            if (
                !Number.isSafeInteger(address) ||
                !Number.isSafeInteger(count) ||
                count < 1 ||
                count > capacity
            )
                return false;
            // The ESP-EMU debug bus exposes a maximum of 4096 bytes per read.
            const bytes = Buffer.alloc(count);
            for (let i = 0; i < count; i += 4096) {
                const n = Math.min(4096, count - i);
                const part = chip.read_memory(address + i, n);
                if (part.length !== n) return false;
                bytes.set(part, i);
            }
            return write(files(bytes));
        },
        sync(chip) {
            const flash = chip.flash_state();
            const copy = ({ offset, bytes }) => Buffer.from(flash.subarray(offset, offset + bytes));
            save({ nvs: copy(nvs), remotes: copy(remotes) });
        },
    };
}

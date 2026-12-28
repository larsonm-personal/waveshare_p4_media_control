import { flashLayout } from "./recovery.mjs";
// The firmware sees a byte-for-byte image of the virtual USB files at boot.
// It alone interprets the files and sends changes back over the virtual cable.
import { randomBytes } from "node:crypto";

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
    return {
        prepare(firmware) {
            const image = Buffer.alloc(size, 0xff);
            firmware.copy(image);
            for (const [key, part] of Object.entries({ nvs, remotes })) {
                if (!saved?.[key]) continue;
                if (saved[key].length !== part.bytes) throw new Error("Invalid flash backing");
                image.set(saved[key], part.offset);
            }
            const data = [field(JSON.stringify(station)), field(randomBytes(48)), field(entropy)];
            for (const [name, bytes] of drive) data.push(field(name), field(bytes));
            const block = field(Buffer.concat(data));
            if (block.length > capacity || firmware.length > size - capacity)
                throw new Error("Virtual drive is too large");
            block.copy(image, size - capacity);
            return image;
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

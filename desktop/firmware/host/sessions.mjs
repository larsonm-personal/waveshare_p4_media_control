// One DPAPI replacement contains the entire room. Temporary files are never
// listed or opened, and the caller can supply a label but never a path.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { deserialize, serialize } from "node:v8";
import { flashFile } from "./disk.mjs";
import { checkDisk } from "./usb.mjs";

export const fixture = "virtual-room/1";
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const label = /^[a-z0-9][a-z0-9_-]{0,39}$/;

function validate({ flash, peers, clock }) {
    if (
        !Buffer.isBuffer(flash.nvs) ||
        flash.nvs.length !== 0x14000 ||
        !Buffer.isBuffer(flash.remotes) ||
        flash.remotes.length !== 256 * 1024
    )
        throw Error("Missing guest partitions.");
    checkDisk(flash.drive);
    if (
        !flash.drive.has("room.jsonc") ||
        !Number.isSafeInteger(clock.ms) ||
        clock.ms < 0 ||
        !Number.isInteger(clock.seed) ||
        clock.next ||
        !clock.paused ||
        peers.keys.length !== 6 ||
        !peers.keys.every((key) => Buffer.isBuffer(key.pfx) && key.pfx.length) ||
        !Array.isArray(peers.story.rows) ||
        !peers.state.denon ||
        !peers.state.assistant ||
        !peers.state.heos ||
        !peers.state.cast ||
        !peers.state.faults ||
        !peers.state.wiring.config ||
        !Array.isArray(clock.history) ||
        !peers.model ||
        !peers.castSession ||
        !peers.credential ||
        !peers.tvKey ||
        peers.state.shield.paired !== Boolean(peers.approved) ||
        peers.state.tv.pending ||
        peers.state.wiring.pending
    )
        throw Error("Incomplete room.");
}

export function sessions(image) {
    const directory = join(process.env.LOCALAPPDATA, "MediaPuck", "VirtualRooms");
    const firmware = digest(readFileSync(image));
    function file(name) {
        if (typeof name !== "string" || !label.test(name)) throw Error("Invalid session name.");
        return flashFile(join(directory, "room-" + name + ".dpapi"));
    }
    return {
        list() {
            if (!existsSync(directory)) return [];
            return readdirSync(directory)
                .flatMap((path) => {
                    const match = /^room-([a-z0-9][a-z0-9_-]{0,39})\.dpapi$/.exec(path);
                    return match ? [match[1]] : [];
                })
                .sort();
        },
        save(name, data) {
            const destination = file(name);
            validate(data);
            if (digest(readFileSync(image)) !== firmware) throw Error("Firmware changed since boot.");
            const bytes = serialize({ ...data, name, fixture, firmware });
            destination.save({ format: "private-room", bytes, checksum: digest(bytes) });
        },
        load(name) {
            const sealed = file(name).load();
            if (
                sealed?.format !== "private-room" ||
                !Buffer.isBuffer(sealed.bytes) ||
                digest(sealed.bytes) !== sealed.checksum
            )
                throw Error("Incomplete save.");
            const data = deserialize(sealed.bytes);
            if (
                data.name !== name ||
                data.fixture !== fixture ||
                data.firmware !== firmware ||
                digest(readFileSync(image)) !== firmware
            )
                throw Error("Different session, fixture or firmware.");
            validate(data);
            return data;
        },
    };
}

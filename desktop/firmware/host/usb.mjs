// Public USB bytes are a separate part of the emulated device snapshot.
// The worker owns them. Editors get a revision and file contents, never flash.
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { MessageChannel } from "node:worker_threads";
import { usbCapacity } from "../emulator/storage.mjs";

export async function exchange(worker, event) {
    const { port1, port2 } = new MessageChannel();
    try {
        worker.postMessage({ ...event, type: "usb", reply: port2 }, [port2]);
        return (await once(port1, "message", { signal: AbortSignal.timeout(15000) }))[0];
    } catch {
        return { error: "The puck did not respond. Reopen USB settings to check the files." };
    } finally {
        port1.close();
    }
}

export function checkDisk(files) {
    if (!(files instanceof Map)) throw Error("Missing USB medium");
    let size = 0;
    for (const [name, bytes] of files) {
        if (
            typeof name !== "string" ||
            !/^(?:[A-Za-z0-9_-]+\/){0,2}[A-Za-z0-9_-]+(?:\.template)?\.(?:jsonc?|svg)$/.test(name) ||
            !Buffer.isBuffer(bytes)
        )
            throw Error("Invalid USB file");
        size += 8 + Buffer.byteLength(name) + bytes.length;
        if (size > usbCapacity) throw Error("Virtual USB is full");
    }
}

export function virtualDisk(flash, restore) {
    const saved = flash.load();
    const drive = saved === undefined ? new Map() : saved.drive;
    checkDisk(drive);
    // For one boot, let firmware see a missing pair and supply its originals.
    // The protected copy stays intact until the full firmware write succeeds.
    const mounted = restore ? new Map(drive) : drive;
    if (restore) {
        mounted.delete("remotes/" + restore + "/profile.jsonc");
        mounted.delete("remotes/" + restore + "/face.svg");
    }
    const repairs = new Set();
    let revision = randomUUID();
    let partitions = { nvs: saved?.nvs, remotes: saved?.remotes };
    let restarting = false;

    function save(next) {
        flash.save({ ...next, drive });
        partitions = next;
    }

    function write(changes) {
        if (restarting) return false;
        const next = new Map(drive);
        for (const [name, bytes] of changes) next.set(name, Buffer.from(bytes));
        try {
            checkDisk(next);
            flash.save({ ...partitions, drive: next });
        } catch {
            return false;
        }
        for (const [name] of changes) {
            drive.set(name, next.get(name));
            if (name.startsWith("remotes/")) repairs.delete(name.split("/")[1]);
        }
        revision = randomUUID();
        return true;
    }

    function edit({ action, version, files, id }) {
        if (restarting) return { error: "Restarting the puck." };
        if (action === "read")
            return {
                version: revision,
                repairs: [...repairs],
                files: Array.from(drive, ([name, bytes]) => [name, bytes.toString("base64")]),
            };
        if (version !== revision) return { error: "USB files changed. Reopen USB settings before saving." };
        if (action === "restore") {
            if (files !== undefined || !repairs.has(id))
                return { error: "No factory pair for this handset." };
            restarting = true;
            return { restore: id };
        }
        if (action !== "write" || !Array.isArray(files) || !files.length)
            return { error: "Choose files to save." };
        const changes = new Map();
        for (const entry of files) {
            if (!Array.isArray(entry) || entry.length !== 2) return { error: "Invalid USB edit." };
            const [name, data] = entry;
            if (
                typeof name !== "string" ||
                typeof data !== "string" ||
                changes.has(name) ||
                name.includes(".template.") ||
                (!drive.has(name) && !/^remotes\/[a-z0-9_-]{1,64}\/(?:face\.svg|profile\.jsonc)$/.test(name))
            )
                return { error: "Choose an editable file on this puck." };
            const bytes = Buffer.from(data, "base64");
            if (bytes.toString("base64") !== data) return { error: "Incomplete USB upload." };
            if (name.startsWith("remotes/")) {
                const limit = name.endsWith(".svg") ? 128 : 64;
                if (bytes.length > limit * 1024) return { error: name + " exceeds " + limit + " KiB." };
            }
            changes.set(name, bytes);
        }
        for (const name of changes.keys()) {
            if (!name.startsWith("remotes/") || drive.has(name)) continue;
            const folder = name.slice(0, name.lastIndexOf("/") + 1);
            for (const item of ["profile.jsonc", "face.svg"])
                if (!drive.has(folder + item) && !changes.has(folder + item))
                    return { error: "Include both profile.jsonc and face.svg for a new handset." };
        }
        if (!write(changes))
            return { error: "Cannot save the USB files. Check the size and available space." };
        // Only the next boot may consume the edit. Reject a late firmware write
        // from this instance before the host has finished restarting the worker.
        restarting = true;
        return { saved: true };
    }
    return {
        drive: mounted,
        saved,
        save,
        write,
        edit,
        repairs,
        get restarting() {
            return restarting;
        },
    };
}

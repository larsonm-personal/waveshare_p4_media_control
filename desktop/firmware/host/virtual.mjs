// Only the virtual launcher owns a session store. Prepare a replacement
// off to the side before stopping a working puck or retiring its peers.
import { mkdtempSync, rmSync } from "node:fs";
import { randomUUID } from "node:crypto";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { machine } from "./machine.mjs";
import { rehearsal } from "./rehearsal.mjs";
import { equipment } from "./equipment.mjs";
import { flashFile } from "./disk.mjs";
import { sessions } from "./sessions.mjs";
import { replay } from "./script.mjs";

export async function virtualRoom({ folder, image, entropy, seed }, report) {
    const store = sessions(image);
    const parent = resolve(tmpdir());
    const workspace = mkdtempSync(join(parent, "puck-room-"));
    if (dirname(workspace) !== parent) throw Error("Unexpected room directory.");
    const options = { folder, image, room: { entropy } };
    let devices,
        board,
        timeline,
        closed = false,
        busy = false;

    async function prepare(saved) {
        const path = join(workspace, randomUUID() + ".dpapi");
        if (saved) flashFile(path).save(saved.flash);
        const time = rehearsal((event) => board.input(event), saved?.clock.seed ?? seed, saved?.clock);
        try {
            const peers = await equipment(time, () => board.disconnect(), saved?.peers);
            return { path, time, peers };
        } catch (error) {
            time.close();
            rmSync(path, { force: true });
            throw error;
        }
    }
    function install(next) {
        devices = next.peers;
        timeline = next.time;
        options.path = next.path;
        options.room.peers = devices.peers;
        options.room.wifi = devices.wifi;
    }
    async function close() {
        if (closed) return;
        closed = true;
        timeline?.close();
        try {
            await board?.close();
        } finally {
            try {
                await devices?.close();
            } finally {
                rmSync(workspace, { recursive: true, force: true, maxRetries: 3 });
            }
        }
    }
    async function replace(saved) {
        const next = await prepare(saved);
        const old = { path: options.path, devices, timeline };
        try {
            if (closed) throw Error("Room closed.");
            await board.boot(undefined, () => {
                install(next);
                timeline.record("puck", saved ? "resume" : "boot");
            });
        } finally {
            if (devices === next.peers) {
                old.timeline.close();
                await old.devices.close();
                rmSync(old.path, { force: true });
            } else {
                next.time.close();
                await next.peers.close();
                rmSync(next.path, { force: true });
            }
        }
    }
    async function session({ action, name, script, overwrite }) {
        if (busy || closed) throw Error("Room busy.");
        busy = true;
        try {
            if (action === "list") return { names: store.list() };
            if (action === "save") {
                if (store.list().includes(name) && overwrite !== true) return { confirm: true };
                await timeline.boundary(async () => {
                    const before = devices.snapshot().commands.at(-1)?.sequence;
                    const reply = await board.usb({ action: "idle" });
                    if (!reply.idle || before !== devices.snapshot().commands.at(-1)?.sequence)
                        throw Error("Puck busy.");
                    const peers = devices.checkpoint();
                    const clock = timeline.snapshot();
                    const flash = flashFile(options.path).load();
                    store.save(name, { peers, clock, flash });
                });
                return { names: store.list() };
            }
            if (action === "resume" || action === "new") {
                await replace(action === "resume" ? store.load(name) : undefined);
                return { booting: true };
            }
            if (action === "export") return { script: devices.script() };
            if (action === "replay") {
                const result = await replay(script);
                return { count: result.actions.length, ms: result.ms };
            }
            throw Error("Invalid session action.");
        } finally {
            busy = false;
        }
    }
    try {
        install(await prepare());
        board = await machine(options, (event) => {
            if (event.type === "elapsed") timeline.elapsed(event.ms);
            else report(event);
        });
        return {
            workspace,
            session,
            get devices() {
                return devices;
            },
            get busy() {
                return busy;
            },
            address: board.address,
            input(event) {
                if (busy && event.type !== "monitor" && event.type !== "release") return;
                if (event.type === "touch" && [event.x, event.y].every(Number.isInteger))
                    timeline.record("dial", "touch", [event.x, event.y]);
                if (event.type === "release") timeline.record("dial", "release");
                if (event.type === "turn" && Number.isInteger(event.steps))
                    timeline.record("dial", "turn", event.steps);
                board.input(event);
            },
            usb: board.usb,
            boot(restore, reset = false) {
                if (closed || busy) throw Error("Room busy.");
                timeline.restart();
                timeline.record("puck", reset ? "reset" : "boot");
                return board.boot(restore, reset ? () => rmSync(options.path, { force: true }) : undefined);
            },
            close,
        };
    } catch (error) {
        await close();
        throw error;
    }
}

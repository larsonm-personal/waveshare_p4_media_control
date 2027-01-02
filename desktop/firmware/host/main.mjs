import { execFile } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { panel } from "./panel.mjs";
import { machine } from "./machine.mjs";
import { wifi, share } from "./lan.mjs";
import { metadata, watchFirmware } from "./watch.mjs";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const runtime = join(root, "build/emulator");
const portable = process.argv.includes("--offline-room");
const virtual = portable || process.argv.includes("--virtual-room");
if (virtual && process.argv.includes("--share")) throw Error("The virtual room cannot be shared.");
const local = await panel(virtual ? 18444 : 18442, receive, usb, virtual);
if (virtual) {
    process.once("SIGINT", () => void close());
    process.once("SIGTERM", () => void close());
}
const state = {
    type: "status",
    label: "Connecting",
    network: virtual ? "Starting isolated network..." : "Checking Wi-Fi...",
    virtual,
    url: "",
    share: false,
    starting: true,
    build: "",
};
let board,
    opening,
    sharing = false,
    requesting = false,
    closing = false,
    station;
function update(change) {
    Object.assign(state, change);
    local.show(state);
}
async function close() {
    if (closing) return;
    closing = true;
    local.close();
    const active = board ?? (await opening?.catch(() => undefined));
    await active?.close();
    process.exit(0);
}
async function boot(restore, reset = false) {
    if (!board || closing) return;
    update({ label: "Booting P4", starting: true, url: "", share: false });
    if (virtual) {
        try {
            await board.boot(restore, reset);
        } catch (error) {
            report({ type: "error", reason: error.message });
            return;
        }
    } else await board.boot(restore);
    board.input({ type: "monitor", active: local.active });
}
function report(event) {
    if (event.type === "boot") {
        const { address, port } = board.address;
        const url = event.port ? "https://" + address + ":" + port + "/" : "";
        update({
            label: "P4 running",
            starting: false,
            url,
            share: !virtual && Boolean(url) && !sharing && !requesting,
            network: url
                ? virtual
                    ? "Loopback only. Use Webmin to discover the simulated devices."
                    : sharing
                      ? "Shared on this Wi-Fi / " + url
                      : "Webmin is available on this PC."
                : "Webmin is off. Check Network info.",
        });
        if (url && process.argv.includes("--share") && !sharing && !requesting) void enable();
    } else if (event.type === "error") {
        console.error("Emulated board stopped", event.reason);
        update({
            label: "Board stopped",
            url: "",
            starting: false,
            share: false,
            network: "Check the local emulator log, then restart.",
        });
    } else local.show(event);
}
async function enable() {
    if (virtual || !state.share) return;
    requesting = true;
    update({ share: false, network: "Approve the Windows firewall prompt to share on Wi-Fi." });
    try {
        await share(station);
        sharing = true;
        board.enable();
        update({ network: "Shared on this Wi-Fi / " + state.url });
    } catch (e) {
        update({ network: e.message, share: true });
    } finally {
        requesting = false;
    }
}
let editing = false;
async function usb(event) {
    if (!board || state.starting || closing || board.busy)
        return { error: "Wait for the puck to finish starting." };
    if (virtual && editing) return { error: "Wait for the previous USB operation." };
    editing = true;
    try {
        const result = await board.usb(event);
        if (result.saved || result.restore) await boot(result.restore);
        return result;
    } finally {
        editing = false;
    }
}
async function session(event) {
    if (!board || state.starting || closing || board.busy || editing)
        return { error: "Wait for the current operation to finish." };
    try {
        const result = await board.session(event);
        if (result.booting) {
            update({ label: "Booting P4", starting: true, url: "", share: false });
            board.input({ type: "monitor", active: local.active });
        }
        return result;
    } catch {
        const errors = new Map([
            [
                "save",
                "Save failed. Finish pairing, release the dial and let pending effects settle. Check the name and available space.",
            ],
            ["resume", "Cannot open this room. Check the Windows account, firmware and fixture version."],
            ["export", "Cannot export. Let pending effects finish. Scripts can contain up to 512 actions."],
            ["replay", "Script rejected. Check the fixture version, actions and expected outcome."],
        ]);
        return { error: errors.get(event.action) ?? "Room operation failed." };
    }
}
function receive(event) {
    if (virtual && event.type === "session") return session(event);
    if (virtual && editing && ["restart", "reset"].includes(event.type)) return undefined;
    if (virtual && board?.busy && !["monitor", "quit", "release"].includes(event.type)) return undefined;
    if (virtual && event.type === "equipment") {
        if (!board || closing || state.starting) return undefined;
        const { devices } = board;
        if (event.action === "mark") return { accepted: devices.mark(1000), snapshot: devices.snapshot() };
        if (event.action === "observe") return { snapshot: devices.snapshot() };
        if (event.action === "fault" || event.action === "clock") {
            const accepted =
                event.action === "clock"
                    ? devices.clock(event.key)
                    : devices.fault(event.device, event.key, event.delay);
            return { accepted, snapshot: devices.snapshot() };
        }
        if (event.action === "wire") {
            const accepted = devices.configure(event.key, event.value);
            return { accepted, snapshot: devices.snapshot() };
        }
        if (event.action === "press") {
            const accepted = devices.press(event.device, event.key);
            return { accepted, snapshot: devices.snapshot() };
        }
        return devices.setup(event.action, event.prompt);
    }
    if (event.type === "quit") void close();
    else if (event.type === "share") void enable();
    else if (event.type === "restart" && !state.starting) void boot();
    else if (event.type === "reset" && virtual && !state.starting) void boot(undefined, true);
    else board?.input(event);
    return undefined;
}

update({});
try {
    if (!virtual) station = await wifi(() => void close());
    const emulator = portable
        ? join(root, "runtime/esp-emu")
        : metadata(join(runtime, "emulator.local.json")).emulator;
    if (portable) {
        const url = "http://" + local.address + "/";
        console.log("Open " + url + " in Edge or Chrome. Use Quit media puck to close.");
        if (process.argv.includes("--open"))
            execFile(join(process.env.SystemRoot, "explorer.exe"), [url], () => {});
    }
    const image = join(root, "hardware/build-live/board-merged.bin");
    if (virtual) {
        const { virtualRoom } = await import("./virtual.mjs");
        opening = virtualRoom({ folder: emulator, image }, report);
        board = await opening;
        update({ workspace: board.workspace });
    } else {
        board = await machine(
            {
                station,
                folder: emulator,
                image,
                path: join(process.env.LOCALAPPDATA, "MediaPuck/ESP-EMU/controller.dpapi"),
            },
            report,
        );
    }
    await boot();
    if (!virtual) watchFirmware(root, runtime, (build) => update({ build }), boot);
} catch (e) {
    console.error("Start failed", e.message);
    update({
        label: "Startup failed",
        network: virtual
            ? "Check the virtual room log and loopback ports. Quit and relaunch."
            : "Check Wi-Fi and the emulator log. Quit and open Media Puck again.",
    });
}

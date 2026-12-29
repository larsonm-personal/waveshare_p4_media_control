import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { panel } from "./panel.mjs";
import { machine } from "./machine.mjs";
import { wifi, share } from "./lan.mjs";
import { metadata, watchFirmware } from "./watch.mjs";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const runtime = join(root, "build/emulator");
const local = await panel(18442, receive, usb);
const state = {
    type: "status",
    label: "Connecting",
    network: "Checking Wi-Fi...",
    url: "",
    share: false,
    starting: true,
    build: "",
};
let board,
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
    await board?.close();
    process.exit(0);
}
async function boot(restore) {
    if (!board || closing) return;
    update({ label: "Booting P4", starting: true, url: "", share: false });
    await board.boot(restore);
    board.input({ type: "monitor", active: local.active });
}
function report(event) {
    if (event.type === "boot") {
        const url = event.port ? "https://" + station.ip + ":18443/" : "";
        update({
            label: "P4 running",
            starting: false,
            url,
            share: Boolean(url) && !sharing && !requesting,
            network: url
                ? sharing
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
    if (!state.share) return;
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
async function usb(event) {
    if (!board || state.starting || closing) return { error: "Wait for the puck to finish starting." };
    const result = await board.usb(event);
    if (result.saved || result.restore) await boot(result.restore);
    return result;
}
function receive(event) {
    if (event.type === "quit") void close();
    else if (event.type === "share") void enable();
    else if (event.type === "restart" && !state.starting) void boot();
    else board?.input(event);
}

update({});
try {
    station = await wifi(() => void close());
    const { emulator } = metadata(join(runtime, "emulator.local.json"));
    board = await machine(
        {
            station,
            folder: emulator,
            image: join(root, "hardware/build-live/board-merged.bin"),
            path: join(process.env.LOCALAPPDATA, "MediaPuck/ESP-EMU/controller.dpapi"),
        },
        report,
    );
    await boot();
    watchFirmware(root, runtime, (build) => update({ build }), boot);
} catch (e) {
    console.error("Start failed", e.message);
    update({
        label: "Startup failed",
        network: "Check Wi-Fi and the emulator log. Quit and open Media Puck again.",
    });
}

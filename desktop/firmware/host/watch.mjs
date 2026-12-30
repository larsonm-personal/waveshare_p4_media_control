// This helper runs the normal firmware build on source edits. It never
// edits the virtual drive. A bad build leaves the current device running.
import { watch, openSync, closeSync, readFileSync, existsSync } from "node:fs";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { once } from "node:events";
import { setTimeout as delay } from "node:timers/promises";

export function metadata(path) {
    return JSON.parse(readFileSync(path, "utf8").replace(/^\uFEFF/, ""));
}
export function source(name, root) {
    // The live image never compiles host commands or synthetic equipment.
    // Cargo manifests still count because they affect workspace resolution.
    if (root === "rust" && /^(?:app[\\/]sim|checks|desktop|tools|probes)[\\/].*\.rs$/.test(name))
        return false;
    return (
        !/(^|[\\/])(build(?!\.rs$|_info\.cmake$|_support[\\/])[^\\/]*|target|tests?|\.\w+|node_modules|managed_components|gen_bmgr_codes|__pycache__)([\\/]|$)/.test(
            name,
        ) &&
        !name.includes(".local.") &&
        /\.(rs|toml|c|cpp|h|hpp|cmake|in|json|jsonc|css|html|js|svg|py|csv|yml)$|Cargo\.lock$|CMakeLists\.txt$|sdkconfig\.(defaults|live|room)$/.test(
            name,
        )
    );
}
// ESP-IDF can merge the same flash image again, including after an unrelated
// edit. Rebooting it would discard active sessions and queued input.
export function watchImage(image, reload) {
    const digest = () => createHash("sha256").update(readFileSync(image)).digest("hex");
    let running = digest();
    return async () => {
        const built = digest();
        if (running === built) return false;
        await reload();
        running = built;
        return true;
    };
}
export function watchFirmware(root, runtime, status, reload) {
    const path = join(runtime, "rebuild.local.json");
    if (!existsSync(path)) return undefined;
    const image = join(root, "hardware/build-live/board-merged.bin");
    const changed = watchImage(image, reload);
    async function update() {
        try {
            status((await changed()) ? "Firmware updated." : "Firmware unchanged.");
        } catch {
            status("Could not reload the firmware. Check the build output.");
        }
    }
    let timer,
        building = false,
        pending = false;
    async function rebuild() {
        if (building) {
            pending = true;
            return;
        }
        building = true;
        status("Building firmware...");
        try {
            const config = metadata(path);
            const log = openSync(join(runtime, "reload.log"), "w");
            let job;
            try {
                job = spawn(
                    config.shell,
                    [
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-File",
                        join(root, "desktop/firmware/build.ps1"),
                        "-LiveRoom",
                    ],
                    {
                        cwd: root,
                        env: {
                            ...process.env,
                            ...config.sdk,
                            Path: [...config.directories, process.env.Path].join(";"),
                        },
                        stdio: ["ignore", log, log],
                        windowsHide: true,
                    },
                );
            } finally {
                closeSync(log);
            }
            const [code] = await once(job, "exit");
            if (code !== 0) throw Error("Build failed");
            await delay(500);
            if (!pending) await update();
        } catch {
            status("Build failed. See build/emulator/reload.log.");
        } finally {
            building = false;
            if (pending) {
                pending = false;
                schedule(rebuild);
            }
        }
    }
    function schedule(fn) {
        clearTimeout(timer);
        timer = setTimeout(fn, 1000);
    }
    const listeners = [];
    for (const directory of [
        "src",
        "rust",
        "modules",
        "hardware",
        "third_party/cmake",
        "desktop/remotes",
        "desktop/firmware/shared",
    ]) {
        listeners.push(
            watch(join(root, directory), { recursive: true }, (_, name) => {
                if (!name) return;
                if (join(root, directory, name) === image) {
                    if (!building) schedule(update);
                } else if (source(name, directory)) schedule(rebuild);
            }),
        );
    }
    return () => {
        clearTimeout(timer);
        for (const item of listeners) item.close();
    };
}

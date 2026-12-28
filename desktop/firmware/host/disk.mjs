import { existsSync, mkdirSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { resolve, join } from "node:path";
import { serialize, deserialize } from "node:v8";
import { fileURLToPath } from "node:url";

// Space for the base64-encoded protected snapshot (USB, NVS and both handset banks).
const limit = 4 * 1024 * 1024;
const protect = fileURLToPath(new URL("./flash.ps1", import.meta.url));
const powershell = join(process.env.SystemRoot, "System32/WindowsPowerShell/v1.0/powershell.exe");

// Keep the virtual USB medium and the private partitions in one atomic snapshot.
// Never replace unreadable flash with an empty puck.
export function flashFile(path) {
    function run(mode, bytes) {
        const child = spawnSync(
            powershell,
            ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", protect, path, mode],
            {
                windowsHide: true,
                maxBuffer: limit,
                timeout: 15000,
                input: bytes?.toString("base64") ?? "",
            },
        );
        if (child.status !== 0) throw Error("Cannot " + mode + " the private ESP-EMU flash.");
        return child.stdout;
    }
    return {
        load() {
            if (!existsSync(path)) return undefined;
            return deserialize(Buffer.from(run("load").toString().trim(), "base64"));
        },
        save(snapshot) {
            mkdirSync(resolve(path, ".."), { recursive: true });
            run("save", serialize(snapshot));
        },
    };
}

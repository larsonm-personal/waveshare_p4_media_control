import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmdirSync, unlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve } from "node:path";

// The RAM verifier uses the whole suite. The board verifier replays only
// actions it can produce through the physical touch and knob interfaces.
export function nativeTrace(executable, commands = []) {
    const dir = mkdtempSync(resolve(tmpdir(), "puck-"));
    const raw = resolve(dir, "frames.rgb565");
    try {
        const lines = execFileSync(resolve(executable), [raw, ...commands], {
            encoding: "utf8",
            windowsHide: true,
        });
        return { trace: lines.trimEnd().split(/\r?\n/), frames: readFileSync(raw) };
    } finally {
        if (existsSync(raw)) unlinkSync(raw);
        rmdirSync(dir);
    }
}

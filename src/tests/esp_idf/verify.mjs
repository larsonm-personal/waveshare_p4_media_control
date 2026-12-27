import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { boot } from "../../../desktop/firmware/shared/boot.mjs";
import { step } from "./emulator.mjs";
import { nativeTrace } from "../../../desktop/firmware/shared/native.mjs";

const [folder, image, native] = process.argv.slice(2);
if (!native) throw new Error("Usage: node verify.mjs ESP_EMU_FOLDER IMAGE.bin DIAL_TRACE_EXE [--heap]");
const pkg = resolve(folder, "www", "pkg");
const { initSync, WasmEmulator } = await import(pathToFileURL(resolve(pkg, "esp_emu.js")));
initSync({ module: readFileSync(resolve(pkg, "esp_emu_bg.wasm")) });
const chip = boot(WasmEmulator, readFileSync(image));
try {
    const { trace, frames } = nativeTrace(native);
    let offset = 0,
        mismatches = 0,
        lastHeap,
        events = 0;
    for (const line of trace) {
        const [command, expected, ...expectedLines] = line.split("|");
        const { state, pixels, heap, lines } = step(chip, command);
        if (JSON.stringify(lines) !== JSON.stringify(expectedLines))
            throw new Error(`${command}: expected log ${expectedLines}, got ${lines}`);
        events += lines.length;
        if (heap) {
            lastHeap = heap;
            if (process.argv.includes("--heap"))
                console.log(
                    `${command || "boot"}  free=${heap.free}  low=${heap.low}  largest=${heap.largest}`,
                );
        }
        if (state !== expected) throw new Error(`${command}: expected ${expected}, got ${state}`);
        const frame = frames.subarray(offset, offset + pixels.length);
        if (!frame.equals(pixels)) {
            let count = 0;
            for (let i = 0; i < pixels.length; i += 2)
                if (frame[i] !== pixels[i] || frame[i + 1] !== pixels[i + 1]) ++count;
            console.error(`${command || "boot"} / ${state} / ${count} pixels differ`);
            ++mismatches;
        }
        offset += pixels.length;
    }
    if (mismatches || offset !== frames.length) throw new Error(`${mismatches} mismatched frames`);
    if (lastHeap) console.log(`Internal heap minimum free: ${lastHeap.low} bytes.`);
    console.log(
        `P4 matched ${trace.length} native states, ${events} output lines and ${offset} RGB565 bytes.`,
    );
} finally {
    chip.free();
}

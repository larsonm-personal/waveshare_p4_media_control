// Run with a merged test image only. The emulator keeps both flash slots across resets.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { boot } from "../../desktop/firmware/shared/boot.mjs";

const [folder, image] = process.argv.slice(2);
if (!image) throw new Error("Expected ESP_EMU_DIR and the probe's merged image");
const pkg = resolve(folder, "www/pkg");
const { initSync, WasmEmulator } = await import(pathToFileURL(resolve(pkg, "esp_emu.js")));
initSync({ module: readFileSync(resolve(pkg, "esp_emu_bg.wasm")) });
const chip = boot(WasmEmulator, readFileSync(image));

function expect(pattern, command) {
    if (command) chip.uart_input(new TextEncoder().encode(command));
    const deadline = Date.now() + 60000;
    let log = "";
    while (Date.now() < deadline) {
        const chunk = chip.run_batch(100000);
        if (chunk) log += chunk;
        if (/PROBE FAIL|abort\(\)|Guru Meditation|assert failed/.test(log)) break;
        if (pattern.test(log)) {
            console.log(log.match(/PROBE [^\r\n]+/g).join("\n"));
            return;
        }
        if (chip.faulted() || chip.needs_restart()) break;
    }
    throw new Error("Expected " + pattern + "\n" + log.slice(-2500));
}

function reboot(slot, pending = false) {
    chip.restart();
    expect(new RegExp("PROBE boot ota_" + slot + " pending=" + Number(pending) + " len=\\d+\\r?\\n"));
}

try {
    expect(/PROBE boot ota_0 pending=0 len=\d+\r?\n/);
    expect(/PROBE interrupted 4096\r?\n/, "p");
    reboot(0);

    // Power loss after activation, before first-boot confirmation.
    expect(/PROBE done\r?\n/, "r");
    reboot(1, true);
    reboot(0);

    // Same application through the USB message protocol, with local confirmation.
    expect(/PROBE done\r?\n/, "f");
    reboot(1, true);
    expect(/PROBE confirmed ota_1\r?\n/, "v");
    reboot(1);

    // Characterize the pinned library when the declared length is 16 bytes high.
    expect(/PROBE finish l .*accepted=1 selected=ota_0[\s\S]*PROBE done\r?\n/, "l");
    reboot(0, true);
    reboot(1);

    // The HTTPS receiver enforces the expected size before starting the writer.
    expect(
        /PROBE closed returned 403.*wrong length refused.*TLS upload \d+ returned 200.*PROBE done\r?\n/s,
        "h",
    );
    reboot(0, true);
    expect(/PROBE confirmed ota_0\r?\n/, "v");
    reboot(0);
    console.log("Passed. HTTPS loopback, framed messages, interrupted write, rollback and confirmation.");
} finally {
    chip.free();
}

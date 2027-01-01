// Run Espressif's unmodified WebAssembly distribution locally. No relay or LAN.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [folder, image] = process.argv.slice(2);
if (!folder || !image) {
    console.error("Usage: node check.mjs ESP_EMU_FOLDER MERGED_FIRMWARE.bin");
    process.exit(2);
}
const pkg = resolve(folder, "www", "pkg");
const { initSync, WasmEmulator } = await import(pathToFileURL(resolve(pkg, "esp_emu.js")));
initSync({ module: readFileSync(resolve(pkg, "esp_emu_bg.wasm")) });
const esp = new WasmEmulator("esp32p4");
esp.load_default_rom();
esp.set_boot_from_rom(true);
esp.load_firmware(readFileSync(image));

let log = "";
const deadline = Date.now() + 45000;
while (Date.now() < deadline && log.length < 30000) {
    const output = esp.run_batch(100000);
    if (!output) continue;
    process.stdout.write(output);
    log += output;
    if (/Returned from app_main|Guru Meditation|abort\(\) was called|assert failed/.test(log)) break;
}
esp.free();
// ESP-IDF 6.1 can log these two lines when the scripted peer closes
// 109 bytes early. Only tolerate them during the one failed read.
const short = /Panasonic short body begins\.\r?\n([\s\S]*?)Panasonic short body rejected\./;
const expected =
    /^E \(\d+\) (?:transport_base: tcp_read error, errno=Socket is not connected|HTTP_CLIENT: transport_read: error - 57347 \| ERROR)$/;
const outside = log.replace(short, (_, during) =>
    during
        .split(/\r?\n/)
        .filter((line) => !expected.test(line))
        .join("\n"),
);
const steps = log.match(/Receiver got GET \/goform\/formiPhoneAppVolume\.xml\?1\+-45\.5 \(0 bytes\)/g) ?? [];
if (
    steps.length !== 2 ||
    !log.includes("Read main-zone labels, visibility and assigned HDMI ports in standby.") ||
    !log.includes("Denon loopback passed (48/48 requests)") ||
    !log.includes("Panasonic status loopback passed (17/17 requests)") ||
    !log.includes("Returned from app_main") ||
    !short.test(log) ||
    /^E \(/m.test(outside)
) {
    console.error("Expected all loopback checks and a clean return from app_main.");
    process.exitCode = 1;
}

import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const [folder, image, lvgl, output, panel, license] = process.argv.slice(2);
if (!output)
    throw new Error(
        "Usage: node pack.mjs ESP_EMU_FOLDER IMAGE.bin LVGL_DIR OUTPUT.html [PANEL_DIR] [EXTRA_LICENSE]",
    );
const pkg = resolve(folder, "www", "pkg");
const fonts = resolve(lvgl, "scripts", "built_in_font", "font_license");
const local = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const pins = JSON.parse(local("../../../third_party/versions.json"));
const shared = (name) => local("../../../desktop/firmware/shared/" + name);
const browser = (name) => local("browser/" + name);
const controls = (name) => (panel ? readFileSync(resolve(panel, name), "utf8") : browser(name));
const notices = [
    `Espressif Systems / ESP-EMU ${pins.github.esp_emu.ref} and ESP-IDF ${pins.github.esp_idf_ram.ref}`,
    "https://github.com/espressif/esp-emulator and https://github.com/espressif/esp-idf",
    readFileSync(resolve(pkg, "LICENSE"), "utf8"),
    `LVGL ${pins.github.lvgl.ref} / https://github.com/lvgl/lvgl`,
    readFileSync(resolve(lvgl, "LICENCE.txt"), "utf8"),
    readFileSync(resolve(fonts, "Montserrat", "OFL.txt"), "utf8"),
    readFileSync(resolve(fonts, "FontAwesome5", "LICENSE.txt"), "utf8"),
    license ? readFileSync(license, "utf8") : "",
].join("\n\n");

// Keep the upstream package external to the repository. A single module in
// a data URL also starts from file:// without a local HTTP server.
const engine = [
    readFileSync(resolve(pkg, "esp_emu.js"), "utf8"),
    shared("boot.mjs"),
    local("emulator.mjs"),
    local("worker.mjs"),
].join("\n");
const content = {
    NOTICES: notices
        .replace(/[ \t]+$/gm, "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;"),
    ENGINE: Buffer.from(engine).toString("base64"),
    WASM: readFileSync(resolve(pkg, "esp_emu_bg.wasm"), "base64"),
    FIRMWARE: readFileSync(image, "base64"),
    STYLES: shared("shell.css") + "\n" + controls("panel.css"),
    PANEL: controls("panel.html"),
    CLIENT:
        shared("panel_pixels.js") +
        "\n" +
        shared("screen.js") +
        "\n" +
        browser("preview.js") +
        "\n" +
        controls("panel.js"),
};
writeFileSync(
    output,
    browser("preview.html").replace(/@@([A-Z]+)@@/g, (_, key) => content[key]),
);

import { serialPlan } from "./emulator/serial_plan.mjs";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

const [emu, merged, output] = process.argv.slice(2);
if (!output) throw new Error("Usage: node pack.mjs ESP_EMU_DIR MERGED_IMAGE OUTPUT.html");
const www = resolve(emu, "www");
const app = dirname(resolve(merged));
const local = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const pins = JSON.parse(local("../../third_party/versions.json"));
const shared = (name) => local("shared/" + name);
const emulator = (name) => local("emulator/" + name);
const monitor = (name) => local("monitor/" + name);
const web = (name) => local("../../modules/local_admin/web/" + name);
const text = (...path) => readFileSync(resolve(...path), "utf8");
const image = readFileSync(merged);
const cache = text(app, "CMakeCache.txt");
const ota = /^PUCK_OTA_DEMO:BOOL=ON$/m.test(cache);
const receiver = /^PUCK_DENON_LOOPBACK:BOOL=ON$/m.test(cache);
const step = /^PUCK_DENON_STEP_DEMO:BOOL=ON$/m.test(cache);
const hid = /^PUCK_HID_DEMO:BOOL=ON$/m.test(cache);
const preview = /^PUCK_DIAL_DEFAULTS:\w+=.+/m.test(cache);
const flash = JSON.parse(text(app, "flasher_args.json"));
const binary = readFileSync(resolve(app, ota ? "trial-1.0.0.bin" : flash.app.file));
const offset = Number(flash.app.offset);
if (flash.app.file !== "media_puck.bin" || !image.subarray(offset, offset + binary.length).equals(binary))
    throw new Error("Merge this build's flash_args first. The board application does not match.");

// Resolve imports at packaging time. Opening the file needs no HTTP server,
// module loader on disk, or cross-origin access to the SDK.
const moduleUrl = (name) => "data:text/javascript;base64," + readFileSync(resolve(www, name), "base64");
const engine = [
    'import {initSync,WasmEmulator} from "' + moduleUrl("pkg/esp_emu.js") + '";',
    'import pb from "' + moduleUrl("vendor/esp_cosim_pb.js") + '";',
    'import {unpackFrame} from "' + moduleUrl("cosim.js") + '";',
    "const protocol = pb.esp_cosim.v1;",
    shared("boot.mjs"),
    emulator("board.mjs"),
    ...(ota
        ? [
              emulator("room_memory.mjs"),
              emulator("ota_host.mjs"),
              emulator("recovery.mjs"),
              emulator("update_fault.mjs"),
              "const serialRanges = " + JSON.stringify(serialPlan(app, image, "trial-1.0.0.bin")) + ";",
          ]
        : []),
    emulator("worker.mjs"),
].join("\n");

const components = resolve(dirname(app), "managed_components");
const fonts = resolve(components, "lvgl__lvgl/scripts/built_in_font/font_license");
const licenses = new Map();
for (const folder of readdirSync(components, { withFileTypes: true })) {
    if (!folder.isDirectory()) continue;
    const path = resolve(components, folder.name);
    const name = readdirSync(path).find((n) => /^licen[cs]e(\.txt)?$/i.test(n));
    if (!name) continue;
    const license = text(path, name).trim();
    if (!licenses.has(license)) licenses.set(license, []);
    licenses.get(license).push(folder.name.replace("__", "/"));
}
const jsonInclude = cache.match(/^PUCK_JSON_INCLUDE:PATH=(.+)$/m)?.[1];
const notices = [
    `ESP-EMU ${pins.github.esp_emu.ref}, ESP-IDF ${pins.github.esp_idf.ref}, Waveshare knob_board and knob_wireless`,
    ...(hid || ota ? ["hid-report-parser", text(app, "hid-parser.LICENSE.txt")] : []),
    ...(receiver || step || ota
        ? [`TinyXML-2 ${pins.github.tinyxml2.ref}`, text(app, "tinyxml2.LICENSE.txt")]
        : []),
    ...(ota
        ? [
              `https://github.com/esp-cpp/espp/tree/v${pins.idf["espp/ota"]}`,
              local("../../modules/firmware_update/espp-LICENSE.txt"),
              "JSON for Modern C++",
              text(jsonInclude, "../LICENSE.MIT"),
          ]
        : []),
    "https://github.com/espressif/esp-emulator",
    "https://github.com/espressif/esp-idf",
    "https://github.com/waveshareteam/ESP32-P4-Knob-Touch-AMOLED-1.75",
    text(www, "pkg/LICENSE"),
    ...Array.from(licenses, ([terms, names]) => names.join(", ") + "\n" + terms),
    text(fonts, "Montserrat/OFL.txt"),
    text(fonts, "FontAwesome5/LICENSE.txt"),
].join("\n\n");
const demo = ota
    ? {
          name: "updates/ota",
          title: "Setup and updates",
          about: "This P4 runs a signed simulation build. USB drive holds the live JSONC settings, read-only templates, Wi-Fi and Home Assistant entry files, and firmware on one FAT volume. Use test credentials only. Virtual flash and its keys are inspectable. LAN admin uses preset test credentials and HTTPS on loopback. Sign in to edit display, button, scene or room settings, or upload firmware. Guest addresses and time jumps are simulated. USB tool uses split espp frames with virtual packet boundaries. The endpoints model the PC inside the chip. This does not exercise Wi-Fi, LAN login, OS drivers or cable detection. Only the dial can approve an OTA install. Serial recovery models the four flash writes and boots the result without a real serial cable. Open dial enables the room controls. Restart and Power cycle keep simulated receiver, TV and switch state. Reload the tab to restore the initial flash and room.",
      }
    : step
      ? {
            name: "step",
            title: "Denon step",
            about: "This P4 can send one absolute volume command to a simulated Denon at 127.0.0.1 inside the chip. It checks the model, source, mute and starting level first. Only the dial can arm the test. Restart for another trial. No radio, audio or room connection is used.",
        }
      : hid
        ? {
              name: "hid",
              title: "Bluetooth HID",
              about: "The phone, Shield, clicker and keyboard are simulated. On Home, arrows follow the receiver input. Shield and Roku navigation goes to the output log. Modified shortcuts only show what was pressed. Compare the numbers on the dial and simulated player. A clicker test stays on the puck. Restart clears all pairings. No Bluetooth radio, audio or LAN connection is used.",
          }
        : receiver
          ? {
                name: "receiver",
                title: "Denon receiver",
                about: "The P4 reads a simulated Denon over its own TCP loopback. Choose Blu-ray for disc reports or Media player for Cast. A report lasts six seconds and cannot change the input. No radio or LAN connection is used.",
            }
          : {
                name: "room",
                title: preview ? "Wheel preview" : "Board monitor",
                about: "Room controls affect only simulated equipment. Try Disconnect, Next input and Reconnect to follow the new source. Drop reply loses one volume or mute response. Switch test changes one outlet until cleared or restarted. The missing radio causes an expected wireless timeout in Serial.",
            };
// Keep the simulator offline. Use the same CSS and LVGL typeface as HTTPS.
const adminStyles = ota
    ? web("webmin.css")
          .replace(
              "/Montserrat-Medium.ttf",
              "data:font/ttf;base64," + readFileSync(resolve(fonts, "../Montserrat-Medium.ttf"), "base64"),
          )
          .replace(
              "/dial-icons.woff",
              "data:font/woff;base64," + readFileSync(resolve(app, "dial-icons.woff"), "base64"),
          )
    : "";
const editorScripts = ota
    ? [
          "dial_knob",
          "dial_svg",
          "display_editor",
          "ring_picker",
          "pages_editor",
          "scenes_editor",
          "room_editor",
          "device_choice",
          "ha_editor",
          "settings_editor",
      ]
          .map((name) => web(name + ".js"))
          .join("\n")
    : "";
const keys =
    hid || ota
        ? monitor("keyboard.html")
              .replace("<!-- navigation -->", hid ? monitor("navigation.html") : "")
              .replace(
                  "<!-- hint -->",
                  hid
                      ? "Pair Shield to try Bluetooth. Hold an arrow to repeat. Esc sends Back. Click Ctrl, then Comma to test a shortcut. Click Ctrl again to release it."
                      : "Hold Ctrl to see shortcuts. Press a key, then Release all. To add a shortcut, open Settings and scroll to Shortcuts.",
              )
        : "";
// Only the picker labels and room references belong to the host. The P4
// reads the actual maps and drawings from its USB volume on eject.
function handsetChoices() {
    const profiles = new URL("../../modules/image_remote/profiles/", import.meta.url);
    const choices = readdirSync(profiles, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => {
            const file = new URL(entry.name + "/profile.jsonc", profiles);
            const { device, id, name, revision } = JSON.parse(
                readFileSync(file, "utf8").replace(/^\/\/.*$/gm, ""),
            );
            return { device, id, name, revision };
        });
    return Buffer.from(JSON.stringify(choices)).toString("base64");
}
const fields = {
    TITLE: demo.title,
    CONTROLS:
        monitor(demo.name + ".html") +
        (hid ? keys : "") +
        (ota
            ? '<div id="roomPanel" hidden>' +
              monitor("room.html") +
              "</div>" +
              '<div id="keyboardPanel" hidden>' +
              keys +
              "</div>" +
              '<script type="application/octet-stream" id="entry-template">' +
              Buffer.from(local("../../modules/wifi_settings/wifi_password_entry.template.json")).toString(
                  "base64",
              ) +
              "</script>" +
              '<script type="application/octet-stream" id="ha-entry-template">' +
              Buffer.from(
                  local("../../modules/ha_enrollment/home_assistant_token_entry.template.json"),
              ).toString("base64") +
              "</script>" +
              '<script type="application/octet-stream" id="handset-choices">' +
              handsetChoices() +
              "</script>" +
              '<script type="application/octet-stream" id="ha-example">' +
              Buffer.from(local("../../docs/examples/home_assistant.example.jsonc")).toString("base64") +
              "</script>" +
              '<script type="application/octet-stream" id="ha-example-entry">' +
              Buffer.from(local("tests/updates/home_assistant_token_entry.test.json")).toString("base64") +
              "</script>" +
              '<script type="application/octet-stream" id="app-wifi">' +
              Buffer.from(local("../../wifi.example.json")).toString("base64") +
              "</script>" +
              ["1.0.0", "1.1.0", "1.0.0-rebuild", "9999.9999.9999"]
                  .map(
                      (v) =>
                          '<script type="application/octet-stream" id="app-' +
                          v.replaceAll(".", "-") +
                          '">' +
                          readFileSync(resolve(app, "trial-" + v + ".bin"), "base64") +
                          "</script>",
                  )
                  .join("")
            : ""),
    ROOM: demo.about,
    NOTICES: notices
        .replace(/[ \t]+$/gm, "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;"),
    ENGINE: Buffer.from(engine).toString("base64"),
    WASM: readFileSync(resolve(www, "pkg/esp_emu_bg.wasm"), "base64"),
    FIRMWARE: image.toString("base64"),
    BUILD: createHash("sha256").update(binary).digest("hex").slice(0, 12),
    STYLES:
        shared("shell.css") +
        "\n" +
        monitor("panel.css") +
        (ota ? "\n" + adminStyles + "\n" + monitor("updates/ota.css") : ""),
    CLIENT: [
        shared("panel_pixels.js") + "\n" + shared("screen.js"),
        ota
            ? [
                  monitor("room.js"),
                  editorScripts,
                  monitor("updates/lan.js"),
                  monitor("updates/room_network.js"),
                  monitor("updates/wifi_entry.js"),
                  monitor("updates/handset_picker.js"),
                  monitor("updates/wheel_editor.js"),
              ].join("\n")
            : "",
        hid || ota ? shared("keyboard_usage.js") + "\n" + monitor("keyboard.js") : "",
        receiver ? "" : monitor(demo.name + ".js"),
        monitor("boot_history.js"),
        monitor("panel.js"),
    ].join("\n"),
};
writeFileSync(
    output,
    monitor("index.html").replace(/@@([A-Z]+)@@/g, (_, key) => fields[key]),
);

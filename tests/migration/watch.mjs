// Exercise the real Windows scheduler, debounce and image-change decision.
// Only the build producer is replaced. No SDK, personal settings or live flash.
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync, unlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { watchFirmware } from "../../desktop/firmware/host/watch.mjs";

const root = mkdtempSync(join(tmpdir(), "puck-reload-"));
const path = (name) => join(root, name);
const put = (name, data) => {
    mkdirSync(dirname(path(name)), { recursive: true });
    writeFileSync(path(name), data);
};
for (const folder of [
    "src",
    "modules",
    "hardware",
    "desktop/firmware/shared",
    "third_party/cmake",
    "desktop/remotes",
    "rust/target",
])
    mkdirSync(path(folder), { recursive: true });
const image = "hardware/build-live/board-merged.bin";
put(
    "runtime/rebuild.local.json",
    JSON.stringify({ shell: process.argv[2] ?? "powershell.exe", sdk: {}, directories: [] }),
);
put("runtime/flash", "saved state");
put("rust/app/product/src/lib.rs", "A");
put("rust/bridge/generate.py", "B");
put("rust/Cargo.lock", "locked");
put("hardware/main/view.js", "C");
put(image, "ABC");
put(
    "desktop/firmware/build.ps1",
    String.raw`param([switch]$LiveRoom)
$ErrorActionPreference = 'Stop'
if (!$LiveRoom) { exit 4 }
$code = Get-Content -Raw -LiteralPath rust/app/product/src/lib.rs
if ($code -eq 'broken') { exit 3 }
$api = Get-Content -Raw -LiteralPath rust/bridge/generate.py
$web = Get-Content -Raw -LiteralPath hardware/main/view.js
$extra = ''
if (Test-Path rust/app/config/build_support/setup.rs) { $extra = Get-Content -Raw -LiteralPath rust/app/config/build_support/setup.rs }
[System.IO.File]::WriteAllText((Join-Path (Get-Location) 'hardware/build-live/board-merged.bin'),"$code$api$web$extra")
`,
);
let builds = 0;
const boots = [],
    messages = [];
const close = watchFirmware(
    root,
    path("runtime"),
    (msg) => {
        if (msg === "Building firmware...") ++builds;
        else messages.push(msg);
    },
    () => boots.push(readFileSync(path(image), "utf8")),
);
const expect = async (edit, message, values) => {
    const before = builds;
    edit();
    for (let i = 0; i < 200 && !messages.length; ++i) await delay(100);
    assert.equal(messages.shift(), message);
    assert.equal(builds, before + 1, "One build per group of edits");
    assert.deepEqual(boots, values);
    assert.equal(readFileSync(path("runtime/flash"), "utf8"), "saved state");
};
try {
    put("rust/target/generated.rs", "ignored");
    put("rust/app/sim/src/dial.rs", "offline");
    put("rust/tools/src/settings.rs", "offline");
    put("rust/desktop/src/app.rs", "offline");
    await delay(1400);
    assert.equal(builds, 0);
    const src = "rust/app/product/src/lib.rs";
    await expect(
        () => {
            put(src, "V");
            put(src, "X");
        },
        "Firmware updated.",
        ["XBC"],
    );
    await expect(() => put("rust/Cargo.lock", "same bytes produced"), "Firmware unchanged.", ["XBC"]);
    await expect(() => put(src, "broken"), "Build failed. See build/emulator/reload.log.", ["XBC"]);
    await expect(() => put(src, "Y"), "Firmware updated.", ["XBC", "YBC"]);
    await expect(() => put("rust/bridge/generate.py", "T"), "Firmware updated.", ["XBC", "YBC", "YTC"]);
    await expect(() => put("hardware/main/view.js", "U"), "Firmware updated.", ["XBC", "YBC", "YTC", "YTU"]);
    const extra = "rust/app/config/build_support/setup.rs";
    await expect(() => put(extra, "+"), "Firmware updated.", ["XBC", "YBC", "YTC", "YTU", "YTU+"]);
    await expect(() => unlinkSync(path(extra)), "Firmware updated.", [
        "XBC",
        "YBC",
        "YTC",
        "YTU",
        "YTU+",
        "YTU",
    ]);
    await delay(1400);
    assert.equal(builds, 8);
    assert.deepEqual(messages, []);
    console.log("8 builds, 6 reloads, identical output and failure kept the image and test flash.");
} finally {
    close();
    rmSync(root, { recursive: true, force: true });
}

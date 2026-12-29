// Exercise the real FAT contents and attributes, local approval and NVS.
import assert from "node:assert/strict";
import { openDriveBoard } from "./drive_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap, restart, scrollToEnd, see, selectDrive, command } = await openDriveBoard(
    process.argv.slice(2),
);
board.allowRestart = true;
const names = [
    "display",
    "pages/home",
    "pages/handsets",
    "pages/handset",
    "pages/scenes",
    "pages/keypad",
    "pages/settings",
    "pages/network",
    "pages/favorites",
    "pages/shortcuts",
    "scenes",
    "room",
];
const nvs = () => Buffer.from(chip.flash_state()).subarray(0x9000, 0x1d000);
const eject = () => command("eject");
const values = (text) => JSON.parse(text.replace(/^\/\/.*$/gm, ""));

function openDrive() {
    selectDrive();
    const files = {};
    for (const [, name, mode, text] of board.serial.matchAll(/^OTA doc (\S+) (\S+) (.+)$/gm)) {
        assert.equal(mode, name.includes(".template.") ? "ro" : "rw");
        files[name] = JSON.parse(text);
        assert.match(files[name], /^\/\//);
    }
    assert.equal(Object.keys(files).length, 72);
    assert.ok(files["pages/setup/menu.jsonc"] && files["pages/setup/menu.template.jsonc"]);
    assert.ok(files["pages/home.jsonc"] && files["pages/home.template.jsonc"]);
    assert.ok(files["pages/network.jsonc"] && files["pages/network.template.jsonc"]);
    assert.equal(files["pages.jsonc"], undefined);
    return files;
}
function copy(edits, fault) {
    sendFile(chip, Buffer.from(JSON.stringify(edits)), fault, "docs");
    see(/OTA state copied/);
    if (fault === "templates") see(/OTA host damaged templates/);
    if (fault === "readonly") {
        for (const name of Object.keys(edits)) assert.ok(board.serial.includes("OTA host read-only " + name));
    }
    assert.doesNotMatch(board.serial, /wheelReview|OTA restart/);
}
function review(edits, fault) {
    copy(edits, fault);
    eject();
    see(/OTA state wheelReview/);
    wait(160);
}
function apply(point = [313, 347]) {
    tap(...point);
    see(/OTA state menu/);
    see(/OTA theme [^\r\n]+\r?\n/);
    assert.match(board.serial, /OTA wheel restored/);
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
}
function openSettings() {
    tap(233, 414); // Open dial in the repaired setup menu.
    see(/OTA state room/);
    tap(233, 411);
    tap(233, 411);
}
function checkExit(active, inactive) {
    const panel = Buffer.from(board.pixels);
    tap(...inactive);
    assert.ok(panel.equals(board.pixels), "Inactive exit changed the Settings panel");
    tap(...active);
    assert.ok(!panel.equals(board.pixels), "Exit did not open Scenes");
    tap(233, 411); // From Scenes, open Settings again.
    assert.ok(panel.equals(board.pixels), "Did not return to Settings");
}

function checkSetup(files) {
    const menuFile = "pages/setup/menu.jsonc";
    const settingsFile = "pages/setup/settings.jsonc";
    const menu = values(files[menuFile]);
    const settings = values(files[settingsFile]);
    const moved = [301, 384];
    Object.assign(
        menu.find((b) => b.action === "room"),
        { center: [0, 184], size: [170, 46] },
    );
    settings.find((b) => b.action === "approve").center = [68, 151];
    const before = nvs();
    const backFile = "pages/setup/details.jsonc";
    const back = values(files[backFile]);
    back[0].center = [0, 128]; // A second tap on Back could install an update.
    copy({ [menuFile]: JSON.stringify(menu), [backFile]: JSON.stringify(back) });
    eject();
    see(/OTA error pages\/setup\/details\.jsonc/);
    wait(180);
    tap(233, 337);
    assert.deepEqual(openDrive(), files, "A rejected button left a partial setup change");
    assert.ok(before.equals(nvs()));
    review({ [menuFile]: JSON.stringify(menu), [settingsFile]: JSON.stringify(settings) });
    assert.match(board.serial, /OTA wheel review setup/);
    const trusted = Buffer.from(board.pixels);
    tap(...moved); // No proposed button can approve its own import.
    assert.ok(trusted.equals(board.pixels));
    assert.ok(before.equals(nvs()));
    apply();

    wait(200);
    const edited = Buffer.from(board.pixels);
    tap(233, 380);
    assert.ok(edited.equals(board.pixels), "The old Open dial position is still active");
    tap(233, 417);
    see(/OTA state room/);
    restart();
    const saved = openDrive();
    assert.deepEqual(values(saved[menuFile]), menu);
    assert.deepEqual(values(saved[settingsFile]), settings);
    review({
        [menuFile]: saved["pages/setup/menu.template.jsonc"],
        [settingsFile]: saved["pages/setup/settings.template.jsonc"],
    });
    const pending = Buffer.from(board.pixels);
    tap(313, 347); // The edited Apply location owns this review.
    assert.ok(pending.equals(board.pixels));
    apply(moved);
    assert.deepEqual(openDrive(), files);
    console.log("Setup reboot, original and moved approval, menu tap and template restore passed.");
}

try {
    const original = openDrive();
    for (const [name, text] of Object.entries(original)) {
        if (!name.includes(".template.")) continue;
        assert.deepEqual(values(original[name.replace(".template.", ".")]), values(text));
    }
    checkSetup(original);
    const before = nvs();
    const display = original["display.template.jsonc"].replace("#77F2CE", "#FF7799");
    const pages = {
        home: values(original["pages/home.template.jsonc"]),
        handset: values(original["pages/handset.template.jsonc"]),
        handsets: values(original["pages/handsets.template.jsonc"]),
        scenes: values(original["pages/scenes.jsonc"]),
        keypad: values(original["pages/keypad.jsonc"]),
        settings: values(original["pages/settings.jsonc"]),
        network: values(original["pages/network.jsonc"]),
        favorites: values(original["pages/favorites.jsonc"]),
        shortcuts: values(original["pages/shortcuts.jsonc"]),
    };
    pages.home.center = "pause";
    pages.home.by_scene = {
        movie: { full_remote: { action: "handset.open", role: "shield" }, left: "pause" },
    };
    const homeKey = { action: "handset.press", role: "tv", button: "home" };
    pages.home.right = homeKey;
    pages.shortcuts.push({ mods: ["ctrl"], key: "h", bind: homeKey });
    const viewer = pages.handset;
    [viewer.left, viewer.right] = [viewer.right, viewer.left];
    viewer.regions.header_height = 120;
    viewer.regions.track.center = [-200, 0];
    const remotes = pages.handsets;
    [remotes.top_right, remotes.bottom_right] = [remotes.bottom_right, remotes.top_right];
    remotes.roles.shield.label = "Streamer";
    pages.home.full_remote = remotes.top_right;
    pages.home.readouts.source = [17, -94, 162];
    pages.settings.list.exit = { center: [-48, 148], size: [144, 44] };
    pages.settings.screen_seconds = [30, 90, 180];
    pages.settings.sleep_minutes = [1, 2, 10];
    pages.network.regions.back = { center: [48, 148], size: [144, 44] };
    pages.network.captions.title = "Link";
    pages.favorites.captions.title = "Movie controls";
    pages.favorites.right = homeKey;
    pages.shortcuts.push({ mods: ["ctrl"], key: "f", bind: { action: "page.open", page: "favorites" } });
    pages.keypad.done = { action: "page.back" };
    pages.keypad.regions.done.size = [160, 50];
    // Both links point to an ID introduced by the same USB edit.
    pages.home.top = { action: "scene.select", scene: "movie" };
    pages.scenes.top_right = { action: "scene.select", scene: "movie" };
    // The two assigned tiles can extend across the hidden lower quarters.
    pages.scenes.bottom_left = "none";
    pages.scenes.bottom_right = "none";
    pages.scenes.regions.top_left.angle = [180, 0];
    pages.scenes.regions.top_right.angle = [0, 180];
    pages.home.regions.right = { radius: [150, 204], angle: [50, 130] };
    pages.shortcuts.push({ mods: ["ctrl"], key: "comma", bind: "play/pause" });
    const edits = {
        "display.jsonc": display,
        "pages/home.jsonc": JSON.stringify(pages.home),
        "pages/handsets.jsonc": JSON.stringify(pages.handsets),
        "pages/handset.jsonc": JSON.stringify(viewer),
        "pages/scenes.jsonc": JSON.stringify(pages.scenes),
        "pages/keypad.jsonc": JSON.stringify(pages.keypad),
        "pages/settings.jsonc": JSON.stringify(pages.settings),
        "pages/network.jsonc": JSON.stringify(pages.network),
        "pages/favorites.jsonc": JSON.stringify(pages.favorites),
        "pages/shortcuts.jsonc": JSON.stringify(pages.shortcuts),
        "scenes.jsonc": original["scenes.jsonc"].replace('"id": "shield"', '"id": "movie"'),
        "room.jsonc": original["room.jsonc"].replace('"shield"', '"movie"'),
    };
    copy(edits);
    restart(); // No eject.
    assert.deepEqual(openDrive(), original);
    copy({ "display.jsonc": "// comment only\n" + original["display.jsonc"] }, "templates");
    eject();
    see(/OTA state menu/);
    assert.doesNotMatch(board.serial, /wheelReview|OTA offer/);
    assert.deepEqual(openDrive(), original, "Missing or truncated templates were not repaired");
    copy({ "pages/home.jsonc": "// unfinished\n{" });
    eject();
    see(/OTA error pages\/home\.jsonc/);
    wait(200);
    tap(233, 337);
    assert.deepEqual(openDrive(), original);
    copy({ "display.jsonc": display, "room.jsonc": edits["room.jsonc"] });
    eject(); // Missing the corresponding scene ID.
    see(/OTA error Invalid wheel settings/);
    wait(200);
    tap(233, 337);
    assert.deepEqual(openDrive(), original);
    review(edits);
    assert.match(board.serial, /OTA wheel review display, pages, scenes, room/);
    tap(145, 347);
    assert.deepEqual(openDrive(), original);
    assert.ok(before.equals(nvs()), "A rejected or abandoned edit changed flash settings");
    console.log(
        "Live/template pairs, attributes, interrupted edits, comments, validation and cancel passed.",
    );

    // Damage the saved setup geometry in flash. Recovery must use the
    // compiled menu and expose an intact USB drive for a fresh import.
    const menu = values(original["pages/setup/menu.jsonc"]);
    menu.find((b) => b.action === "room").center = [0, 181];
    edits["pages/setup/menu.jsonc"] = JSON.stringify(menu);
    review(edits);
    apply();
    const flash = chip.flash_state();
    const marker = nvs().indexOf('"center":[0,181]');
    assert.ok(marker >= 0, "Expected the saved setup button in NVS");
    flash[0x9000 + marker] = 0;
    chip.load_firmware(flash);
    board.powerCycle();
    assert.deepEqual(openDrive(), original);
    console.log("Damaged setup record recovered through the embedded menu.");
    review(edits);
    apply();
    assert.match(board.serial, /OTA theme .*--accent:#FF7799/);
    const saved = openDrive();
    for (const key of names) {
        const file = key + ".jsonc",
            template = key + ".template.jsonc";
        assert.deepEqual(values(saved[file]), values(edits[file]));
        assert.equal(saved[template], original[template]);
    }
    // A file manager can carry a template's read-only attribute onto the live copy.
    review(
        {
            "display.jsonc": saved["display.template.jsonc"],
            "pages/keypad.jsonc": saved["pages/keypad.template.jsonc"],
            "pages/favorites.jsonc": saved["pages/favorites.template.jsonc"],
            "pages/handsets.jsonc": saved["pages/handsets.template.jsonc"],
        },
        "readonly",
    );
    apply();
    assert.match(board.serial, /OTA theme .*--accent:#77F2CE/);
    const partial = openDrive();
    assert.equal(partial["display.jsonc"], original["display.jsonc"]);
    assert.equal(partial["pages/keypad.jsonc"], original["pages/keypad.jsonc"]);
    assert.equal(partial["pages/favorites.jsonc"], original["pages/favorites.jsonc"]);
    assert.equal(partial["pages/handsets.jsonc"], original["pages/handsets.jsonc"]);
    assert.equal(partial["pages/handset.jsonc"], saved["pages/handset.jsonc"]);
    assert.equal(partial["pages/home.jsonc"], saved["pages/home.jsonc"]);
    assert.equal(partial["pages/scenes.jsonc"], saved["pages/scenes.jsonc"]);
    assert.equal(partial["pages/shortcuts.jsonc"], saved["pages/shortcuts.jsonc"]);
    console.log("Linked edits survived reboot. Restored display, keypad and handset picker from templates.");

    eject();
    see(/OTA state menu/);
    wait(200);
    openSettings();
    const movedExit = [185, 381];
    const factoryExit = [233, 411];
    checkExit(movedExit, factoryExit);
    tap(233, 143); // 60 seconds (not listed) -> 90.
    tap(233, 203); // 240 minutes wraps to 2. One minute is too short.
    tap(233, 143); // Skip 180 and wrap to 30.
    tap(233, 143); // Include the starting 60 for this visit.
    tap(233, 143); // Back to 90.
    tap(233, 263); // Playback time
    scrollToEnd();
    tap(233, 263); // Save display
    assert.match(board.serial, /Display settings saved/);
    restart();
    const fromDial = openDrive();
    const active = values(fromDial["display.jsonc"]);
    assert.equal(active.elapsed_time, true);
    assert.equal(active.dark_after_seconds, 90);
    assert.equal(active.deep_sleep_after_minutes, 2);
    assert.equal(fromDial["pages/settings.jsonc"], saved["pages/settings.jsonc"]);
    assert.equal(fromDial["room.jsonc"], saved["room.jsonc"]);
    assert.deepEqual(values(fromDial["pages/setup/menu.jsonc"]), menu);
    assert.deepEqual(values(fromDial["pages/home.jsonc"]), pages.home);
    assert.deepEqual(values(fromDial["pages/shortcuts.jsonc"]), pages.shortcuts);
    assert.deepEqual(values(fromDial["pages/network.jsonc"]), pages.network);
    review({ "pages/network.jsonc": fromDial["pages/network.template.jsonc"] });
    apply();
    const networkReset = openDrive();
    assert.equal(networkReset["pages/network.jsonc"], original["pages/network.jsonc"]);
    assert.equal(networkReset["pages/settings.jsonc"], saved["pages/settings.jsonc"]);
    review({ "pages/settings.jsonc": networkReset["pages/settings.template.jsonc"] });
    apply();
    const restored = openDrive();
    assert.equal(restored["pages/settings.jsonc"], original["pages/settings.jsonc"]);
    assert.deepEqual(values(restored["display.jsonc"]), active);
    assert.equal(restored["pages/home.jsonc"], saved["pages/home.jsonc"]);
    eject();
    see(/OTA state menu/);
    wait(200);
    openSettings();
    checkExit(factoryExit, movedExit);
    console.log("USB moved the Settings exit. Restoring it kept the edited Home readout.");
    scrollToEnd();
    board.serial = "";
    tap(233, 323); // Restore defaults
    tap(233, 263);
    see(/OTA wheel cleared/);
    assert.deepEqual(openDrive(), original);
    console.log("On-dial edits reflected in the live file. Restore defaults reset all wheel files.");
} finally {
    chip.free();
}

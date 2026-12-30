import { flashLayout } from "../../emulator/recovery.mjs";
// Same device and NVS for the HTTPS editor, the dial and the USB files.
import "../../../../modules/local_admin/tests/check_room.mjs";
import "../../../../modules/local_admin/tests/check_portal.mjs";
import "../../../../modules/local_admin/tests/check_pages.mjs";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openBoard } from "../test_board.mjs";
import { sendFile } from "../../emulator/ota_host.mjs";

const { chip, board, wait, tap } = await openBoard(process.argv.slice(2));
board.allowRestart = true;
const command = (line) => chip.uart_input(new TextEncoder().encode(line + "\n"));
const snapshot = (start, end) => Buffer.from(chip.flash_state().subarray(start, end));

function see(pattern) {
    for (let i = 0; i < 500; ++i) {
        const match = board.serial.match(pattern);
        if (match) return match;
        const failure = board.serial.match(/(?:OTA error|Guru Meditation|abort\(\)|assert failed)[^\r\n]*/);
        if (failure) throw Error("Waiting for " + pattern + " | " + failure[0]);
        wait(50);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-750));
}
function open() {
    see(/OTA state menu/);
    wait(200);
    board.serial = "";
    tap(233, 183);
    see(/OTA state login/);
    see(/OTA LAN retry 0\b/);
    command("login pc");
    see(/OTA state armed/);
}
function openDrive() {
    see(/OTA state menu/);
    wait(200);
    board.serial = "";
    tap(233, 307);
    see(/OTA state armed 2 USB drive/);
}
function read(section) {
    board.serial = "";
    command(section);
    const data = JSON.parse(see(new RegExp("^OTA " + section + " (.+)$", "m"))[1]);
    see(/OTA state armed/);
    return data;
}
const actions = { display: "view", pages: "bind", scenes: "tile", room: "room" };
function draft(section, json, status = 200) {
    board.serial = "";
    sendFile(chip, Buffer.from(json), "normal", "draft " + actions[section]);
    see(new RegExp("OTA HTTPS draft " + status + "\\b"));
    see(/OTA state armed/);
    assert.doesNotMatch(board.serial, /OTA (wheel review|LAN closed)|IR preview/);
    if (status === 200) return JSON.parse(see(/^OTA draft (.+)$/m)[1]);
    assert.doesNotMatch(board.serial, /^OTA draft /m);
    return null;
}
function post(section, json, status, fault = "normal") {
    board.serial = "";
    sendFile(chip, Buffer.from(json), fault, actions[section]);
    see(new RegExp("OTA HTTPS " + section + " " + status + "\\b"));
    if (status === 200 || status === 422) see(/OTA state armed/);
    else if (status === 202) {
        see(/OTA state wheelReview/);
        assert.match(board.serial, /OTA LAN closed/);
    } else see(/OTA error Settings edit refused/);
    wait(160);
}

try {
    const apps = snapshot(0x20000, flashLayout.drive);
    // Start from an already customized wheel. A display edit must preserve it.
    openDrive();
    command("layouts");
    see(/OTA factory layouts passed/);
    const homeFile = () => JSON.parse(see(/^OTA doc pages\/home\.jsonc rw (.+)$/m)[1]);
    const template = () => JSON.parse(see(/^OTA doc pages\/home\.template\.jsonc ro (.+)$/m)[1]);
    const factory = template();
    const scenes = () => JSON.parse(see(/^OTA doc scenes\.jsonc rw (.+)$/m)[1]);
    const renamed = scenes().replace('"label": "Shield"', '"label": "Cinema"');
    assert.notEqual(renamed, scenes());
    const customized = homeFile().replace('"center": "play/pause"', '"center": "pause"');
    assert.notEqual(customized, homeFile());
    const setup = () => JSON.parse(see(/^OTA doc pages\/setup\/menu\.jsonc rw (.+)$/m)[1]);
    const controls = JSON.parse(setup().replace(/^\/\/.*$/gm, ""));
    controls.find((b) => b.action === "room").center = [30, 147];
    const edits = {
        "pages/home.jsonc": customized,
        "scenes.jsonc": renamed,
        "pages/setup/menu.jsonc": JSON.stringify(controls),
    };
    sendFile(chip, Buffer.from(JSON.stringify(edits)), "normal", "docs");
    see(/OTA state copied/);
    command("eject");
    see(/OTA state wheelReview/);
    wait(160);
    tap(313, 347);
    open();
    const preview = read("dial");
    assert.deepEqual(Object.keys(preview).sort(), [
        "Favorites",
        "Home",
        "Keypad",
        "Network",
        "Scenes",
        "Settings",
    ]);
    assert.ok(preview.Settings.length > 1);
    const hasText = (commands, text) => commands.some((cmd) => cmd[0] === "text" && cmd[4].includes(text));
    assert.ok(hasText(preview.Network[0], "Network info"));
    assert.ok(hasText(preview.Network[0], "Checking connection..."));
    assert.ok(hasText(preview.Network[0], "Build "));
    assert.ok(hasText(preview.Favorites[0], "Favorites"));
    assert.ok(hasText(preview.Scenes[0], "Cinema"));
    assert.ok(hasText(preview.Settings[0], "Screen off"));
    assert.ok(hasText(preview.Settings.at(-1), "Restore defaults"));
    assert.ok(preview.Home[0].some((cmd) => cmd[0] === "arc"));
    const original = read("display");
    const settings = snapshot(0x9000, 0x1d000);
    const next = structuredClone(original);
    next.theme.colors.accent = "#FF7799";
    next.dark_after_seconds = 90;
    next.elapsed_time = !original.elapsed_time;
    const edit = JSON.stringify(next);

    assert.deepEqual(draft("display", JSON.stringify(original)), preview);
    const displayDraft = draft("display", edit);
    assert.ok(displayDraft.Home[0].some((cmd) => cmd.includes(0xff7799)));
    assert.ok(hasText(displayDraft.Home[0], "34:07"));
    assert.ok(hasText(displayDraft.Scenes[0], "Cinema"));
    draft("display", "{", 422);
    draft("display", '{"volume_ring":false,' + edit.slice(1), 422);
    assert.deepEqual(read("dial"), preview);
    assert.ok(snapshot(0x9000, 0x1d000).equals(settings), "Preview wrote settings");
    post("display", JSON.stringify(original), 200);
    post("display", JSON.stringify({ ...next, deep_sleep_after_minutes: 1 }), 422);
    post("display", '{"volume_ring":false,' + edit.slice(1), 422);
    post("display", JSON.stringify({ ...next, room: {} }), 422);
    assert.deepEqual(read("display"), original);
    post("display", edit, 202);
    tap(145, 347);
    console.log("Invalid drafts and unchanged settings left the grant available. Dial cancelled.");

    for (const fault of ["origin", "nogrant", "nosession"]) {
        open();
        post("display", edit, fault === "nosession" ? 401 : 403, fault);
        tap(233, 337);
    }
    open();
    assert.deepEqual(read("display"), original);
    post("display", edit, 202, "replay");
    assert.match(board.serial, /OTA HTTPS replay 403/);
    assert.ok(snapshot(0x9000, 0x1d000).equals(settings), "Settings written before approval");
    console.log("Denied requests, cross-endpoint grant reuse and pre-approval NVS passed.");

    tap(313, 347);
    see(/OTA state menu/);
    assert.match(board.serial, /OTA wheel restored/);
    // The menu can appear one UART read before the panel finishes publishing its theme.
    see(/OTA theme .*--accent:#FF7799/);
    open();
    assert.deepEqual(read("dial"), displayDraft);
    assert.deepEqual(read("display"), next);
    wait(160);
    tap(233, 354);
    openDrive();
    assert.equal(homeFile(), customized);
    const parse = (match) => JSON.parse(JSON.parse(match[1]).replace(/^\/\/.*$/gm, ""));
    assert.deepEqual(parse(see(/^OTA doc display\.jsonc rw (.+)$/m)), next);
    assert.deepEqual(parse(see(/^OTA doc display\.template\.jsonc ro (.+)$/m)), original);
    assert.deepEqual(JSON.parse(setup().replace(/^\/\/.*$/gm, "")), controls);
    assert.ok(snapshot(0x20000, flashLayout.drive).equals(apps), "Display edit modified a firmware slot");
    console.log(
        "Approved display restored over HTTPS and USB. Edited page, template and both apps unchanged.",
    );

    // Use the same boot and prove an edit in the other direction also preserves settings.
    command("eject");
    open();
    const before = snapshot(0x9000, 0x1d000);
    const data = read("pages");
    assert.ok(!("setup" in data.pages));
    draft("pages", JSON.stringify({ ...data.pages, setup: { menu: controls } }), 422);
    assert.deepEqual(Object.keys(data).sort(), ["choices", "defaults", "devices", "labels", "pages"]);
    assert.deepEqual(data.defaults.home, JSON.parse(factory.replace(/^\/\/.*$/gm, "")));
    assert.equal(data.devices.denon.configured, true);
    assert.equal(data.devices.denon.compression.name, "Dynamic Compression");
    assert.equal(data.devices.player.name, "Player / Shield");
    assert.deepEqual(
        data.labels.map((s) => s.label),
        ["Blu-ray", "Cinema", "Roku", "Phone"],
    );
    assert.deepEqual(data.labels[1], { id: "shield", label: "Cinema" });
    assert.deepEqual(data.pages, {
        ...data.defaults,
        home: JSON.parse(customized.replace(/^\/\/.*$/gm, "")),
    });
    assert.deepEqual(data.choices.home.center, ["play/pause", "play", "pause", "none"]);
    assert.deepEqual(data.choices.keypad.keyboard, ["follow player", "off"]);
    assert.deepEqual(data.choices.scenes.cancel, ["cancel scene", "none"]);
    assert.equal(data.defaults.scenes.cancel, "cancel scene");
    const savePages = (value, status, fault) => post("pages", JSON.stringify(value), status, fault);
    const example = JSON.parse(
        readFileSync(new URL("../../../../ir-buttons.example.json", import.meta.url)),
    ).pages;
    savePages(data.pages, 200);
    savePages({ home: { bottom: "none" } }, 422);
    savePages({ scenes: { top_left: "select scene 2" } }, 422);
    savePages({ settings: { rows: ["volume ring", "volume ring"] } }, 422);
    savePages({ settings: { screen_seconds: [30, 30] } }, 422);
    savePages({ settings: { sleep_minutes: [1441] } }, 422);
    savePages({ home: { right: example.home.right } }, 422); // Private timings.
    savePages({ room: {} }, 422);
    assert.deepEqual(read("pages"), data);

    const changed = structuredClone(data.pages);
    changed.home.right = example.home.top;
    changed.home.top = { action: "page.open", page: "scenes" };
    changed.home.readouts.source = [16, -96, 152];
    changed.playback.readouts.video = false;
    changed.playback.captions.status = "Listening";
    changed.settings.screen_seconds = [20, 90, 300];
    changed.settings.sleep_minutes = [1, 5, 25];
    changed.settings.list.height = 54;
    changed.settings.list.exit = { center: [-48, 148], size: [144, 44] };
    changed.settings.list.exit_label = "Return";
    changed.settings.captions.screen = "Idle time";
    changed.network.regions.back = { center: [48, 148], size: [144, 44] };
    changed.network.captions.title = "Link";
    changed.network.captions.back = "Done";
    changed.network.readouts.heading = [10, -170, 228];
    changed.network.readouts.build = false;
    changed.home.regions.top = { radius: [150, 204], angle: [320, 40] };
    const compression = (value) => ({ device: "denon", action: "compression", value });
    const levels = ["off", "low", "medium", "high", "auto"].map(compression);
    const chooser = { device: "denon", action: "compression", choose: true };
    levels.push(chooser);
    for (const slot of ["left", "top", "right", "bottom"])
        assert.deepEqual(
            data.choices.home[slot].filter((v) => v.device === "denon"),
            levels,
        );
    savePages({ home: { right: compression("loud") } }, 422);
    changed.home.bottom = { ...compression("off"), label: "Movie" };
    changed.home.left = chooser;
    changed.favorites.captions.title = "Movie controls";
    changed.favorites.top = { ...chooser, label: "Sound" };
    changed.favorites.right = { action: "handset.press", role: "tv", button: "home" };
    changed.shortcuts.push({ mods: ["ctrl"], key: "f", bind: { action: "page.open", page: "favorites" } });
    changed.home.by_scene = { shield: { bottom: { ...compression("low"), label: "Late" } } };
    const fixed = data.labels.map(({ id }) => ({ action: "scene.select", scene: id }));
    assert.deepEqual(
        data.choices.scenes.top_left.filter((v) => v.action === "scene.select"),
        fixed,
    );
    changed.scenes.top_left = fixed[1];
    changed.scenes.top_right = fixed[0];
    changed.scenes.regions.top_left = { radius: [88, 220], angle: [255, 313] };
    changed.scenes.regions.bottom_left.angle = [196, 250];
    changed.scenes.regions.bottom.size = [160, 54];
    changed.scenes.retry = "none";
    changed.scenes.cancel = "none";
    changed.receiver.left = "louder";
    changed.receiver.right = "quieter";
    changed.remote.active = "none";
    changed.observer.bottom = "none";
    changed.step.arm = "none";
    changed.keypad.keyboard = "off";
    changed.keypad.top_left = { action: "player.home" };
    changed.keypad.top_right = { action: "player.back" };
    changed.keypad.regions.top_right = { center: [159, -94], radius: 35 };
    changed.keypad.done = { action: "page.back" };
    changed.shortcuts.push({ mods: ["ctrl"], key: "1", bind: { action: "scene.select", scene: "shield" } });
    changed.settings.rows = ["playback time", "screen timeout"];
    changed.settings.sections = ["shortcuts.open", "display.rows", "defaults.review"];
    changed.menus.find((m) => m.source === "shortcuts").back = "menu.close";
    changed.menus.find((m) => m.source === "switches").row = "none";
    const pretty = JSON.stringify(changed, null, 1);
    assert.ok(pretty.length > 8192 && pretty.length < 16384);
    const layout = draft("pages", pretty);
    assert.ok(hasText(layout.Favorites[0], "Movie controls"));
    assert.ok(hasText(layout.Favorites[0], "Sound"));
    assert.ok(hasText(layout.Favorites[0], "No remote"));
    assert.ok(hasText(layout["Home / shield"][0], "Late"));
    assert.ok(!hasText(layout.Home[0], "Late"));
    assert.ok(layout.Home[0].some((c) => c[0] === "text" && c[1] === 249 && c[2] === 137 && c[3] === 152));
    assert.ok(
        layout.Settings[0].some(
            (c) => c[0] === "text" && c[1] === 185 && c[2] === 381 && c[4].includes("Return"),
        ),
    );
    assert.ok(hasText(layout.Settings[0], "Idle time"));
    const network = layout.Network[0];
    assert.ok(
        network.some(
            (c) => c[0] === "text" && c[1] === 243 && c[2] === 63 && c[3] === 228 && c[4] === "Link",
        ),
    );
    assert.ok(network.some((c) => c[0] === "text" && c[1] === 281 && c[2] === 381 && c[4].includes("Done")));
    assert.ok(!hasText(network, "Build "));
    assert.ok(layout.Settings[0].some((c) => c[0] === "list" && c[2] === 125 && c[4] === 216));
    assert.ok(layout.Settings.length < displayDraft.Settings.length);
    assert.ok(hasText(layout.Settings[0], "Shortcuts"));
    assert.ok(hasText(layout.Settings[0], "Restore defaults"));
    assert.ok(!hasText(layout.Settings[0], "Save display"));
    assert.ok(layout.Scenes[0].some((c) => c[0] === "text" && c[1] < 100 && c[4] === "Cinema"));
    assert.ok(layout.Scenes[0].some((c) => c[0] === "box" && c[3] === 160 && c[4] === 54));
    assert.ok(
        layout.Keypad[0].some((cmd) => cmd[0] === "box" && cmd[1] === 357 && cmd[2] === 104 && cmd[5] === 35),
    );
    assert.ok(
        layout.Home[0].some((cmd) => cmd[0] === "arc" && cmd[3] === 204 && cmd[5] === 231 && cmd[6] === 309),
    );
    draft("pages", '{"home":{"bottom":"none"}}', 422);
    assert.deepEqual(read("pages"), data);
    assert.deepEqual(read("dial"), displayDraft);
    assert.ok(snapshot(0x9000, 0x1d000).equals(before), "Page preview wrote settings");
    savePages(changed, 202, "replay");
    assert.match(board.serial, /OTA HTTPS replay 403/);
    assert.match(board.serial, /OTA wheel review pages/);
    assert.ok(snapshot(0x9000, 0x1d000).equals(before), "Page change written before approval");
    tap(313, 347);
    open();
    assert.deepEqual(read("pages").pages, changed);
    const updated = read("dial");
    assert.deepEqual(updated, layout);
    console.log("Drafts matched applied layouts, including IR labels and Settings rows.");
    assert.ok(hasText(updated.Home[0], example.home.top.label));
    assert.ok(
        hasText(updated.Home[0], "Movie") &&
            hasText(updated.Home[0], data.devices.denon.compression.chooseLabel),
    );
    assert.ok(updated.Scenes[0].some((cmd) => cmd[0] === "text" && cmd[4] === "Cinema" && cmd[1] < 233));
    assert.ok(updated.Home[0].some((cmd) => cmd.includes(0xff7799)));
    assert.deepEqual(read("display"), next);
    wait(160);
    tap(233, 354);
    openDrive();
    assert.equal(template(), factory);
    assert.equal(scenes(), renamed);
    const sceneTemplate = parse(see(/^OTA doc scenes\.template\.jsonc ro (.+)$/m));
    for (const [name, page] of Object.entries(changed)) {
        const rows = name === "menus" ? page.map((row) => ["menu_" + row.source, row]) : [[name, page]];
        for (const [stem, expected] of rows)
            assert.deepEqual(
                parse(see(new RegExp("^OTA doc pages/" + stem + "\\.jsonc rw (.+)$", "m"))),
                expected,
            );
    }
    assert.deepEqual(parse(see(/^OTA doc display\.jsonc rw (.+)$/m)), next);
    assert.ok(snapshot(0x20000, flashLayout.drive).equals(apps), "Page edit modified a firmware slot");
    command("eject");
    open();
    const { scenes: savedScenes, groups, bindings } = read("scenes");
    assert.equal(bindings["receiver.input"], "input");
    assert.equal(bindings["tv.input"], "tvInput");
    assert.equal(bindings["receiver.compression"], "compression");
    assert.deepEqual(
        groups.map((g) => g.id),
        ["audio_off", "audio_on"],
    );
    const beforeScenes = snapshot(0x9000, 0x1d000);
    assert.deepEqual(savedScenes, JSON.parse(renamed.replace(/^\/\/.*$/gm, "")));
    post("scenes", JSON.stringify(savedScenes), 200);
    post("scenes", JSON.stringify([savedScenes[1], savedScenes[1]]), 422);
    draft("scenes", JSON.stringify([{ ...savedScenes[1], receiver: "off" }]), 422);
    const revised = structuredClone(savedScenes);
    // Preserve a check-only TV goal through preview, approval, and USB.
    revised[3].ensure = { "tv.input": "HDMI_2" };
    post("scenes", JSON.stringify(revised), 422); // This scene leaves the TV off.
    revised[3].tv = "leave";
    Object.assign(revised[2], { label: "Music", playback: "phone", input: "Bluetooth", tv: "off" });
    revised[2].audio.compression = "medium";
    revised[1].ensure = { "receiver.input": "MPLAY", "receiver.compression": "off" };
    post("scenes", JSON.stringify(revised), 422); // Two ways of setting the same input.
    delete revised[1].input;
    delete revised[1].audio.compression;
    revised[0].rules = [
        {
            when: "after_route",
            if: { device: "denon", field: "signal.codec", equals: "DTS-HD MA" },
            then: [{ ensure: "receiver.compression", value: "high" }],
            else: [{ ensure: "receiver.compression", value: "low" }],
            unknown: "skip",
        },
    ];
    post("scenes", JSON.stringify(revised), 422); // A rule conflicts with fixed compression.
    delete revised[0].audio.compression;
    // Neither a removed target nor a collision with a numbered tile can be saved.
    post("scenes", JSON.stringify(revised.slice(1)), 422);
    post("scenes", JSON.stringify([revised[2], revised[1], revised[0], revised[3]]), 422);
    [revised[0], revised[1]] = [revised[1], revised[0]];
    const sceneDraft = draft("scenes", JSON.stringify(revised));
    assert.ok(sceneDraft.Scenes[0].some((c) => c[0] === "text" && c[1] < 100 && c[4] === "Cinema"));
    assert.ok(sceneDraft.Scenes[0].some((c) => c[0] === "text" && c[1] > 233 && c[4] === "Blu-ray"));
    assert.ok(hasText(sceneDraft.Scenes[0], "Music"));
    assert.ok(!hasText(sceneDraft.Scenes[0], "Roku"));
    assert.equal(sceneDraft.Scenes[0].filter((cmd) => cmd[0] === "text" && cmd[4] === "\uf293").length, 2);
    assert.deepEqual(read("dial"), updated);
    assert.deepEqual(read("scenes").scenes, savedScenes);
    post("scenes", JSON.stringify(revised), 202, "replay");
    assert.match(board.serial, /OTA HTTPS replay 403/);
    assert.match(board.serial, /OTA wheel review scenes/);
    assert.ok(snapshot(0x9000, 0x1d000).equals(beforeScenes), "Scenes changed before approval");
    tap(313, 347);
    open();
    assert.deepEqual(read("dial"), sceneDraft);
    assert.deepEqual(read("scenes").scenes, revised);
    const buttons = read("pages");
    assert.deepEqual(
        buttons.labels,
        revised.map(({ id, label }) => ({ id, label })),
    );
    assert.deepEqual(buttons.pages, changed);
    assert.deepEqual(read("display"), next);
    wait(160);
    tap(233, 354);
    openDrive();
    assert.deepEqual(parse(see(/^OTA doc scenes\.jsonc rw (.+)$/m)), revised);
    assert.deepEqual(parse(see(/^OTA doc scenes\.template\.jsonc ro (.+)$/m)), sceneTemplate);
    assert.ok(snapshot(0x20000, flashLayout.drive).equals(apps), "Scene edit modified a firmware slot");
    console.log("Scene validation, preview, approval, button labels and USB readback passed.");
    const roomTemplate = parse(see(/^OTA doc room\.template\.jsonc ro (.+)$/m));
    const room = parse(see(/^OTA doc room\.jsonc rw (.+)$/m));
    command("eject");
    open();
    const beforeRoom = snapshot(0x9000, 0x1d000);
    const choices = revised.map(({ id, label }) => ({ id, label }));
    assert.deepEqual(read("room"), { room, scenes: choices });
    post("room", JSON.stringify(room), 200);
    draft("room", JSON.stringify({ ...room, demo: { initial_scene: "missing" } }), 422);
    draft("room", JSON.stringify({ ...room, scene_worker: { max_attempts: 0 } }), 422);
    post("room", JSON.stringify({ ...room, home_assistant: { token: "private" } }), 422);
    const plan = structuredClone(room);
    plan.receiver_guard.before_power_change = "audio_on";
    post("room", JSON.stringify(plan), 422);
    plan.receiver_guard.before_power_change = "audio_off";
    plan.subscenes.audio_on.receiver_on_ms = 2200;
    plan.receiver_guard.off_lead_ms = 1800;
    plan.properties = {
        source: {
            set: { device: "denon", action: "input" },
            read: { device: "denon", field: "main_zone.input" },
        },
        bass: {
            set: { device: "home_assistant", action: "switch", target: "sub_a" },
            read: { device: "home_assistant", field: "state", target: "sub_b" },
        },
    };
    plan.subscenes.audio_on.set.bass = "on";
    delete plan.subscenes.audio_on.set.sub_a;
    post("room", JSON.stringify(plan), 422);
    plan.properties.bass.read.target = "sub_a";
    plan.scene_worker.max_attempts = 4;
    plan.demo.volume.max_db = -8.5;
    plan.switches.sub_a.label = "Front sub";
    plan.remotes.disc = { profile: "panasonic-n2qayb001206", revision: 1, mode: "ip_only" };
    const packs = snapshot(flashLayout.remotes, flashLayout.remotes + 0x40000);
    const body = JSON.stringify(plan);
    assert.deepEqual(draft("room", body), {});
    assert.deepEqual(read("room").room, room);
    post("room", body, 202, "replay");
    assert.match(board.serial, /OTA HTTPS replay 403/);
    assert.match(board.serial, /OTA wheel review room/);
    assert.ok(snapshot(0x9000, 0x1d000).equals(beforeRoom), "Room changed before approval");
    assert.ok(
        snapshot(flashLayout.remotes, flashLayout.remotes + 0x40000).equals(packs),
        "Webmin installed artwork before approval",
    );
    tap(313, 347);
    see(/Remote pack active 1/);
    assert.equal(
        snapshot(flashLayout.remotes + 0x20004, flashLayout.remotes + 0x20008).toString("ascii"),
        "RMT2",
    );
    open();
    assert.deepEqual(read("room"), { room: plan, scenes: choices });
    assert.equal(read("scenes").bindings.source, "input");
    assert.deepEqual(read("scenes").scenes, revised);
    assert.deepEqual(read("pages").pages, changed);
    assert.deepEqual(read("display"), next);
    wait(160);
    tap(233, 354);
    openDrive();
    assert.deepEqual(parse(see(/^OTA doc room\.jsonc rw (.+)$/m)), plan);
    assert.deepEqual(parse(see(/^OTA doc room\.template\.jsonc ro (.+)$/m)), roomTemplate);
    assert.ok(snapshot(0x20000, flashLayout.drive).equals(apps), "Room edit modified a firmware slot");
    assert.deepEqual(JSON.parse(setup().replace(/^\/\/.*$/gm, "")), controls);
    console.log("Room validation, single approval, restart and USB readback passed.");
    command("eject");
    see(/OTA state menu/);
    wait(200);
    tap(233, 380);
    see(/OTA state room/);
    const start = board.serial.length;
    tap(55, 233);
    board.turn(-3);
    wait(350);
    tap(233, 411); // Back
    assert.doesNotMatch(board.serial.slice(start), /Sent |Denon compression |Denon volume /);
    tap(55, 233);
    tap(233, 263); // Medium
    see(/Denon compression Medium confirmed/);
    tap(55, 233);
    tap(233, 263);
    see(/Denon compression Medium already set/);
    assert.equal(board.serial.slice(start).match(/Sent Denon compression Medium/g)?.length, 1);
    tap(233, 411); // Shield overrides the ordinary Off button.
    see(/Denon compression Low confirmed/);
    assert.doesNotMatch(board.serial.slice(start), /Sent Denon compression Off/);
    assert.doesNotMatch(board.serial.slice(start), /IR preview|Sent (?:Plug|TV|Denon (?!compression))/);
    tap(411, 233);
    see(/IR preview \(right\).*OpenInfrared 31929ce2.*INFO \/ OSD/);
    console.log("Page choices, compression taps, shared grant, USB agreement and a moved IR preview passed.");
    board.serial = "";
    tap(233, 55); // The edited top button opens Scenes.
    tap(336, 130); // Blu-ray stayed on the right through the scene reorder and restart.
    see(/Blu-ray ready/);
    assert.match(
        board.serial,
        /Sent Denon input Blu-ray.*Denon codec DTS-HD MA.*then -> compression High.*Sent Compression High/s,
    );
    assert.equal(board.serial.match(/then -> compression/g)?.length, 1);
    assert.doesNotMatch(board.serial, /Sent (?:Front sub|Plug B)|else -> compression/);
    board.serial = "";
    tap(233, 411); // Blu-ray inherits the same position from ordinary Home.
    see(/Denon compression Off confirmed/);
    assert.doesNotMatch(board.serial, /Sent Denon compression Low/);
    console.log("The same Home button set Low for Shield and Off for Blu-ray.");
    console.log(
        "The saved rule waited for the disc input and selected compression once with both outlets left on.",
    );
} finally {
    chip.free();
}

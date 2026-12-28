import { flashLayout } from "../../emulator/recovery.mjs";
// Enroll from the shared drive before LAN admin has ever been opened.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { sendFile } from "../../emulator/ota_host.mjs";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    origin,
    entry,
    token,
    tokenCases,
    nvs,
    left,
    right,
    links,
    see,
    command,
    open,
    read,
    post,
    find,
} from "./ha_board.mjs";

const live = "home_assistant.jsonc",
    secret = "home_assistant_token_entry.json";
const sample = readFileSync(
    new URL("../../../../docs/examples/home_assistant.example.jsonc", import.meta.url),
    "utf8",
);
const form = readFileSync(
    new URL("../../../../modules/ha_enrollment/home_assistant_token_entry.template.json", import.meta.url),
);
const drive = () => Buffer.from(chip.flash_state().subarray(flashLayout.drive, flashLayout.remotes));
const values = (text) => JSON.parse(text.replace(/^\/\/.*$/gm, ""));
const pair = { [live]: sample, [secret]: entry };
const empty = { origin: "", switches: { sub_a: { entity_id: "" }, sub_b: { entity_id: "" } } };

function clean() {
    assert.doesNotMatch(board.serial, /offline-ha-test-only|Bearer |sealed:v1:|switch\/turn_/);
    assert.ok(!nvs().includes(token));
    assert.ok(drive().includes(form), "Missing blank HA entry in FAT");
}
function mount(expected, blank = empty) {
    see(/OTA state menu/);
    wait(160);
    board.serial = "";
    tap(233, 307);
    see(/OTA state armed 2 USB drive/);
    clean();
    const current = JSON.parse(see(/^OTA doc home_assistant\.jsonc rw (.+)$/m)[1]);
    const template = JSON.parse(see(/^OTA doc home_assistant\.template\.jsonc ro (.+)$/m)[1]);
    assert.deepEqual(values(current), expected);
    assert.deepEqual(values(template), blank);
    return template;
}
function copy(files, fault) {
    sendFile(chip, Buffer.from(JSON.stringify(files)), fault, "docs");
    see(/OTA state copied/);
    if (fault === "readonly") assert.ok(board.serial.includes("OTA host read-only " + secret));
    if (files[secret]) assert.ok(drive().includes(files[secret]));
}
function eject(files, { pattern = /OTA state wheelReview/, fault } = {}) {
    const before = nvs();
    copy(files, fault);
    command("eject");
    see(pattern);
    wait(160);
    clean();
    assert.doesNotMatch(board.serial, /OTA offer|OTA state installing/);
    assert.ok(nvs().equals(before), "An unapproved edit changed NVS");
}
function reject(files, reason) {
    eject(files, { pattern: reason });
    tap(233, 337);
}
function approve() {
    see(/OTA wheel review ha/);
    tap(313, 347);
}

try {
    // Leave firmware files on the drive. Even an account edit with no changed
    // values must end this handoff without offering an old update.
    mount(empty);
    sendFile(chip, Buffer.from("interrupted update"), "extra");
    see(/OTA state copied/);
    restart();
    const blankAccount = mount(empty);
    // A setup layout must never replace the account document during review.
    eject({ [live]: "// No account change\n" + blankAccount }, { pattern: /OTA state menu/ });
    mount(empty);
    copy(pair, "readonly");
    restart(); // Never import an interrupted copy.
    for (const sample of tokenCases) {
        mount(empty);
        reject(
            { ...pair, [secret]: JSON.stringify({ version: 1, token: sample.token }) },
            sample.valid ? /OTA error Authorization refused/ : /OTA error Check HA server and token/,
        );
    }
    mount(empty);
    reject(
        { ...pair, [live]: sample.replace('"origin"', '"token":"wrong file","origin"') },
        /OTA error Invalid HA settings/,
    );
    mount(empty);
    reject({ ...pair, "room.jsonc": "{}" }, /OTA error Save settings separately/);
    mount(empty);
    eject(pair, { fault: "readonly" });
    tap(145, 347);
    mount(empty);
    eject(pair);
    approve();
    open();
    const active = read();
    assert.equal(active.origin, origin);
    assert.deepEqual(
        active.roles.map((r) => r.entity_id),
        [left.entity_id, right.entity_id],
    );
    assert.ok(nvs().includes("sealed:v1:"));
    assert.deepEqual(read("ha-check"), { states: { sub_a: "on", sub_b: "off" } });
    assert.equal(find("").switches[0].entity_id, left.entity_id);
    console.log("USB first-use, entry reset, rejection, cancel and Webmin token reuse passed.");

    const reversed = { origin, switches: { sub_a: right, sub_b: left } };
    post({ switches: reversed.switches }, 202);
    tap(313, 347);
    mount(reversed);
    reject(
        { [live]: sample.replace(origin, "https://different.test") },
        /OTA error Check HA server and token/,
    );
    mount(reversed);
    eject({ [live]: sample }); // Same server, saved credential.
    approve();
    mount({ origin, ...links });
    eject({ [secret]: entry }); // Token-only replacement still requires approval.
    approve();
    const template = mount({ origin, ...links });
    eject({ [live]: template });
    approve();
    open();
    assert.equal(read().enrolled, false);
    post({ origin, token: "" }, 422, "draft link");
    console.log("Webmin to USB, origin binding, links-only edit, token replacement and forget passed.");

    const { room } = read("room");
    room.lighting_scenes = { movie_lights: { label: "Movie lights" } };
    post(room, 202, "room");
    tap(313, 347);
    const blank = { ...empty, lighting_scenes: { movie_lights: { entity_id: "" } } };
    const scene = { entity_id: "scene.movie_lights" };
    mount(blank, blank);
    eject({
        ...pair,
        [live]: JSON.stringify({ origin, ...links, lighting_scenes: { movie_lights: scene } }),
    });
    approve();
    open();
    assert.equal(read().roles.find((r) => r.lighting).entity_id, scene.entity_id);
    find("");
    post({ ...links, lighting_scenes: { movie_lights: { entity_id: "" } } }, 202);
    tap(313, 347);
    mount({ ...blank, origin, ...links }, blank);
    console.log("A USB lighting link reached Webmin. Unlinking kept both outlets and the blank template.");
} finally {
    chip.free();
}

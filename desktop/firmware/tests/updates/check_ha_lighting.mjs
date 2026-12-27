// A lighting preset is a one-shot service call, independent of switch feedback.
import assert from "node:assert/strict";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    links,
    left,
    see,
    command,
    open,
    read,
    post,
    find,
    apply,
} from "./ha_board.mjs";

const role = "movie_lights";
const preset = { entity_id: "scene.movie_lights" };
const activate = { device: "home_assistant", action: "activate_scene", target: role, label: "Lights" };

try {
    open();
    const { room } = read("room");
    room.lighting_scenes = { [role]: { label: "Movie lights" } };
    // A lighting request cannot supply required feedback or guard receiver power.
    room.subscenes.audio_on.set[role] = "on";
    post(room, 422, "room");
    delete room.subscenes.audio_on.set[role];
    room.switches.sub_a.feedback = "accepted";
    post(room, 422, "room");
    room.switches.sub_a.feedback = "state";
    post(room, 202, "room");
    apply();

    const { pages, devices } = read("pages");
    assert.deepEqual(devices.home_assistant.activate_scene.targets, [
        { id: role, label: "Movie lights", linked: false },
    ]);
    pages.home.right = { ...activate, value: "off" };
    post(pages, 422, "bind");
    pages.home.right = activate;
    post(pages, 202, "bind");
    apply();

    const found = find();
    assert.equal(found.switches.find((item) => item.entity_id === preset.entity_id).state, "ready");
    post({ switches: { sub_a: preset } }, 422);
    post({ ...links, lighting_scenes: { [role]: left } }, 422);
    post({ ...links, lighting_scenes: { [role]: { entity_id: "scene.cleaning" } } }, 422);
    post({ ...links, lighting_scenes: { [role]: preset } }, 202);
    apply();
    assert.equal(read().roles.find((item) => item.lighting).entity_id, preset.entity_id);
    assert.deepEqual(read("ha-check"), { states: { sub_a: "on", sub_b: "off" } });
    assert.doesNotMatch(
        board.serial,
        /OTA test lighting activated|OTA test HA discovery|scene\.movie_lights/,
    );
    const saved = read("pages");
    assert.equal(saved.devices.home_assistant.activate_scene.targets[0].linked, true);
    assert.doesNotMatch(JSON.stringify(saved), /scene\.movie_lights|switch\.rack_/);

    restart();
    see(/OTA state menu/);
    wait(180);
    tap(233, 380);
    see(/OTA linked available/);
    command("tryha");
    see(/OTA linked active/);
    see(/^READINGS\t.*\tOn\tOff$/m);
    wait(200);
    command("dropha");
    see(/without a reply/);
    tap(411, 233);
    see(/HA lighting scene movie_lights uncertain. No retry/);
    wait(3000);
    assert.equal(board.serial.match(/OTA test lighting activated/g)?.length, 1);
    tap(411, 233);
    see(/HA lighting scene movie_lights accepted/);
    assert.doesNotMatch(board.serial, /movie_lights.*confirmed|Sent Denon off/);
    assert.equal(board.serial.match(/OTA test lighting activated/g)?.length, 2);
    assert.doesNotMatch(board.serial, /OTA test-outlet|scene\.movie_lights|Bearer |sealed:v1:/);

    command("outlets");
    see(/OTA switches offline/);
    see(/^READINGS\t.*\tUnknown\tUnknown$/m);
    tap(411, 233);
    board.turn(-1);
    see(/Sent Denon volume/);
    tap(233, 411);
    tap(233, 233);
    see(/Waiting for Plug A reading/);
    assert.doesNotMatch(board.serial, /OTA test lighting activated|OTA test-outlet|Sent Denon off/);
    console.log(
        "One call per tap, no replay on a lost reply. Volume works and standby still waits for both outlets.",
    );

    // The server still accepts outlet credentials. A lighting rejection alone
    // must stop both services and discard previously usable switch readings.
    restart();
    see(/OTA state menu/);
    wait(180);
    tap(233, 380);
    see(/OTA linked available/);
    command("tryha");
    see(/OTA linked active/);
    see(/^READINGS\t.*\tOn\tOff$/m);
    command("denylight");
    see(/reject the next lighting request/);
    tap(411, 233);
    see(/OTA test lighting authorization refused/);
    see(/HA lighting scene movie_lights refused/);
    see(/OTA linked stopped/);
    see(/^READINGS\t.*\tUnknown\tUnknown$/m);
    tap(411, 233);
    tap(233, 411);
    tap(233, 233);
    see(/Denon standby blocked/);
    assert.equal(board.serial.match(/OTA linked stopped/g)?.length, 1);
    assert.doesNotMatch(board.serial, /OTA test lighting activated|OTA test-outlet|HA read |Sent Denon off/);
    console.log("A lighting refusal stopped the shared account and held standby.");
} finally {
    chip.free();
}

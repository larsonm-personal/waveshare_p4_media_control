import assert from "node:assert/strict";
import {
    chip,
    board,
    tap,
    restart,
    command,
    see,
    origin,
    token,
    tokenCases,
    nvs,
    left,
    right,
    links,
    open,
    read,
    post,
    find,
    apply,
} from "./ha_board.mjs";

function inspect() {
    const before = nvs();
    const result = read("ha-check");
    assert.ok(nvs().equals(before), "Reading saved links changed the account");
    assert.doesNotMatch(
        board.serial,
        /OTA test HA discovery|OTA test-outlet|OTA test lighting activated|switch\.|light\./,
    );
    return result;
}

try {
    open();
    const initial = read();
    assert.equal(initial.enrolled, false);
    assert.match(inspect().error, /Set up Home Assistant/);
    assert.deepEqual(
        initial.roles.map((r) => r.id),
        ["sub_a", "sub_b"],
    );
    const before = nvs();
    post(links, 422); // No prior successful lookup.
    post({ origin: "http://127.0.0.1", token }, 422, "draft link");
    // Valid but unrecognized credentials must reach the fixture. Reject malformed entries locally.
    for (const sample of tokenCases) {
        if (sample.valid) assert.equal(find(sample.token).error, "Authorization refused");
        else post({ origin, token: sample.token }, 422, "draft link");
    }
    const list = find().switches;
    assert.ok(token.length > 63);
    assert.deepEqual(
        list.map((s) => s.entity_id),
        [
            left.entity_id,
            right.entity_id,
            "switch.reading_lamp",
            "light.ceiling",
            "switch.cabinet",
            "scene.movie_lights",
            "scene.cleaning",
        ],
    );
    assert.deepEqual(
        list.map((s) => s.state),
        ["on", "off", "off", "off", "unavailable", "ready", "unavailable"],
    );
    post({ switches: { sub_a: left, sub_b: left } }, 422);
    post({ switches: { sub_a: { entity_id: "light.ceiling" } } }, 422);
    post({ switches: { sub_a: { entity_id: "switch.absent" } } }, 422);
    post({ switches: { sub_b: { entity_id: "switch.cabinet" } } }, 422);
    post({ switches: { other: left } }, 422);
    post(links, 202);
    assert.ok(nvs().equals(before), "Discovery or staging wrote NVS");
    tap(145, 347);
    open();
    assert.deepEqual(read(), initial);
    post(links, 422); // No pending token survives cancellation.
    find();
    post(links, 202, "link", "replay");
    assert.match(board.serial, /OTA HTTPS replay 403/);
    apply();
    restart();
    open();
    assert.deepEqual(inspect(), { states: { sub_a: "on", sub_b: "off" } });
    const active = read();
    assert.equal(active.enrolled, true);
    assert.equal(active.origin, origin);
    assert.deepEqual(
        active.roles.map((r) => r.entity_id),
        [left.entity_id, right.entity_id],
    );
    assert.ok(!nvs().includes(token));
    assert.ok(nvs().includes("sealed:v1:"));
    assert.doesNotMatch(JSON.stringify(read("room")), /rack_left|rack_right|192\.0\.2\.163|127\.0\.0\.1/);
    post({ origin: "https://different.test", token: "" }, 422, "draft link");
    assert.deepEqual(find("").switches, list);
    assert.ok(find("wrong").error);
    post(links, 422);
    assert.deepEqual(read(), active);
    console.log("HA discovery, token reuse, cancellation, grant, assignment and origin checks passed.");

    // Add an unrelated public role. Its group can run before or after a route.
    const { room } = read("room");
    room.switches.lamp = { label: "Reading lamp", via: "home_assistant", feedback: "state" };
    room.subscenes.lights_down = { label: "Lights down", set: { lamp: "off" } };
    post(room, 202, "room");
    apply();
    const current = read();
    assert.equal(current.roles.find((r) => r.id === "lamp").entity_id, "");
    assert.equal(current.roles.find((r) => r.id === "sub_a").entity_id, left.entity_id);
    const data = read("scenes");
    assert.ok(data.groups.some((g) => g.id === "lights_down"));
    const scenes = data.scenes;
    scenes[0].before = ["lights_down"];
    scenes[1].after_route = ["audio_on", "lights_down"];
    post(scenes, 202, "tile");
    apply();
    const revised = read("scenes");
    assert.deepEqual(revised.scenes, scenes);
    assert.deepEqual(find("").switches, list);
    // Ignore an unlinked role, leave the candidate and edit grant intact.
    assert.deepEqual(inspect(), { states: { sub_a: "on", sub_b: "off" } });
    // Give the parked lamp a link and swap the two identically named outlets.
    post({ switches: { sub_a: right, sub_b: left, lamp: { entity_id: "switch.reading_lamp" } } }, 202);
    apply();
    assert.equal(read().roles.find((r) => r.id === "lamp").entity_id, "switch.reading_lamp");
    assert.deepEqual(inspect(), { states: { lamp: "off", sub_a: "off", sub_b: "on" } });
    command("denyha");
    see(/OTA test account revoked/);
    const refused = inspect();
    assert.match(refused.error, /authorize Home Assistant again/);
    assert.ok(!refused.states);
    assert.equal(board.serial.match(/OTA test HA authorization refused/g)?.length, 1);
    console.log("Only assigned entities were read. Authorization failure stopped at the first refusal.");
    post({ disconnect: true }, 202);
    apply();
    const forgotten = read();
    assert.equal(forgotten.enrolled, false);
    assert.match(inspect().error, /Set up Home Assistant/);
    assert.doesNotMatch(board.serial, /authorization refused/);
    assert.ok(forgotten.roles.every((r) => !r.entity_id));
    post({ origin, token: "" }, 422, "draft link");
    assert.deepEqual(read("room").room, room);
    console.log("New roles, per-scene timings, saved links and disconnect passed without changing the room.");
} finally {
    chip.free();
}

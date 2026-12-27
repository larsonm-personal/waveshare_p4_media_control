// One standalone lamp, the real P4 dial, and the same HTTPS service used by scenes.
import assert from "node:assert/strict";
import {
    chip,
    board,
    wait,
    tap,
    restart,
    token,
    left,
    links,
    see,
    command,
    open,
    read,
    post,
    find,
    apply,
} from "./ha_board.mjs";

const on = { device: "home_assistant", action: "switch", target: "lamp", value: "on", label: "Lamp on" };
const off = { ...on, value: "off", label: "Lamp off" };
function publicOnly(data) {
    const text = JSON.stringify(data);
    assert.doesNotMatch(
        text,
        /switch\.(rack_|reading_)|light\.ceiling|Bearer |sealed:v1:|192\.0\.2\.163|127\.0\.0\.1/,
    );
    assert.ok(!text.includes(token));
}
function writes(expected) {
    publicOnly(board.serial);
    assert.deepEqual(
        [...board.serial.matchAll(/^OTA test-outlet (.+)$/gm)].map((m) => m[1]),
        expected,
    );
}
function startDial() {
    tap(313, 347);
    see(/OTA state menu/);
    wait(180);
    tap(233, 380);
    see(/OTA linked available/);
    command("tryha");
    see(/OTA linked active/);
    see(/^READINGS\t.*\tOff\tOn\tOff$/m);
    wait(200);
    writes([]);
}

try {
    open();
    const { room } = read("room");
    room.switches.lamp = { label: "Reading lamp", via: "home_assistant", feedback: "state" };
    post(room, 202, "room");
    apply();
    const menu = read("pages");
    publicOnly(menu);
    assert.deepEqual(
        menu.devices.home_assistant.switch.targets.map((t) => t.id),
        ["lamp"],
    );
    const { pages } = menu;
    pages.home.right = { ...on, target: "sub_a" };
    post(pages, 422, "bind");
    pages.home.right = on;
    pages.home.left = off;
    post(pages, 202, "bind");
    apply();
    assert.deepEqual(read("pages").pages, pages);
    find();
    post({ switches: { ...links.switches, lamp: left } }, 422);
    post({ switches: { ...links.switches, lamp: { entity_id: "switch.cabinet" } } }, 422);
    post({ switches: { ...links.switches, lamp: { entity_id: "light.ceiling" } } }, 202);
    startDial();
    command("dropha");
    see(/without a reply/);
    tap(411, 233);
    see(/HA lamp on confirmed/);
    assert.match(
        board.serial,
        /Sent HA lamp on via Home Assistant HTTPS.*HA write unconfirmed.*HA read Reading lamp on/s,
    );
    tap(411, 233);
    see(/HA lamp on already set/);
    writes(["4 on"]);
    command("lagha");
    see(/previous state once/);
    tap(55, 233);
    see(/HA lamp off confirmed/);
    assert.match(
        board.serial,
        /OTA test returned previous switch state.*HA read Reading lamp on.*HA read Reading lamp off.*HA lamp off confirmed/s,
    );
    writes(["4 off"]);
    console.log("One light write per change, including a lost reply. No protected outlet writes.");

    restart();
    open();
    assert.deepEqual(read("ha-check"), { states: { lamp: "off", sub_a: "on", sub_b: "off" } });
    find("");
    post(links, 202);
    apply();
    const saved = read();
    assert.equal(saved.roles.find((r) => r.id === "lamp").entity_id, "");
    for (const [id, link] of Object.entries(links.switches))
        assert.equal(saved.roles.find((r) => r.id === id).entity_id, link.entity_id);
    find("");
    post({ switches: { ...links.switches, lamp: { entity_id: "switch.reading_lamp" } } }, 202);
    startDial();
    tap(411, 233);
    see(/HA lamp on confirmed/);
    writes(["3 on"]);
    console.log("Unlink and reassignment kept the other links and reused the same public buttons.");
} finally {
    chip.free();
}

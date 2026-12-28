import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { openRoom, password } from "./board.mjs";
import { assistant, token } from "./assistant.mjs";
const [folder, image] = process.argv.slice(2);
const ha = await assistant();
const origin = "http://192.0.2.12:8123";
const route = (host, port) => (host === "192.0.2.12" && port === 8123 ? ha.target : null);
const drive = new Map();
function edit(name, update) {
    const doc = JSON.parse(readFileSync(new URL("../../src/defaults/" + name + ".json", import.meta.url)));
    update(doc);
    drive.set(name + ".jsonc", Buffer.from(JSON.stringify(doc)));
}
edit("room", (room) => {
    room.switches.lamp = { label: "Lamp", via: "home_assistant", feedback: "state" };
    room.lighting_scenes = { movie: { label: "Movie" } };
    room.remotes.tv.mode = "ip_first";
    room.remotes.tv.ir = { destination: "infrared.wardrobe", device: "LG", commands: { up: "Up" } };
});
edit("pages/home", (home) => {
    home.right = {
        device: "home_assistant",
        action: "switch",
        target: "lamp",
        value: "on",
        label: "Lamp on",
    };
    home.left = { device: "home_assistant", action: "activate_scene", target: "movie", label: "Movie" };
});
let s;
async function boot(saved) {
    s = await openRoom(folder, image, { route, drive, saved });
    await s.until(() => s.board.serial.includes("Webmin ready"), "boot");
    await s.api("login", { password });
    const view = await s.api("state");
    assert.ok(!view.remoteError, view.remoteError);
    await s.api("input", { page: "home", version: view.dial.version });
    await s.advance(1100);
    return s.api("allow-pairing", { allow: true, password });
}
async function sample(role, state) {
    for (let i = 0; i < 18; i++) {
        const view = await s.api("state");
        if (view.readings.home_assistant?.[role]?.state === state) return view;
        await s.advance(220);
    }
    throw Error("Missing " + role + " " + state);
}
async function press(x, y) {
    const { dial } = await s.api("state");
    return s.api("input", { version: dial.version, gesture: `touch ${x} ${y} ${x} ${y}` });
}
try {
    const start = await boot();
    assert.equal(start.connected.home_assistant, false);
    const form = { origin, token, attempt: "browser", allow_http: true };
    await s.operation("switches", { ...form, allow_http: false }, 400);
    await s.operation("switches", { ...form, origin: "http://192.0.3.1" }, 400);
    assert.equal(ha.reads.length, 0);
    const list = await s.operation("switches", form);
    assert.ok(list.choices["switch.first"]);
    assert.ok(!list.choices["sensor.private"]);
    assert.deepEqual(list.accessories, ["lamp"]);
    const links = {
        origin,
        attempt: "browser",
        switches: { sub_a: "switch.first", sub_b: "switch.second", lamp: "light.lamp" },
        lighting_scenes: { movie: "scene.movie" },
    };
    const preview = await s.operation("check-links", links);
    assert.equal(preview.states.sub_b, "on");
    const saved = await s.operation("assign", links);
    assert.equal(saved.connected.home_assistant, true);
    await sample("sub_a", "off");
    assert.equal(ha.writes.length, 0);
    assert.match(drive.get("home_assistant.jsonc").toString(), /switch.first/);
    for (const buf of [...drive.values(), s.flash.nvs]) assert.ok(!buf.includes(token));
    assert.ok(!JSON.stringify(saved).includes(token));
    console.log("HA enrollment and read-only preview passed. Token stays off the drive.");
    const targets = await s.operation("ir-destinations", {});
    assert.deepEqual(Object.keys(targets).sort(), ["infrared.wardrobe", "remote.hall"]);
    assert.equal(targets["remote.hall"].unavailable, true);
    await s.api("ir-commands", { entity_id: "remote.hall" }, 400);
    const catalog = await s.operation("ir-commands", { entity_id: "infrared.wardrobe" });
    assert.deepEqual(catalog.devices, { LG: ["Up", "Down"] });
    assert.ok(!JSON.stringify(catalog).includes("private-state"));
    assert.equal(ha.writes.length, 0);
    console.log("IR discovery excluded receivers. Listing learned buttons transmitted no key.");
    await press(401, 233);
    await sample("lamp", "on");
    assert.deepEqual(ha.writes, [{ path: "/api/services/light/turn_on", data: { entity_id: "light.lamp" } }]);
    await press(60, 233);
    await s.until(() => ha.writes.length >= 2, "movie scene", 2400);
    assert.equal(ha.writes[1].path, "/api/services/scene/turn_on");
    await s.advance(240);
    const { dial } = await s.api("state");
    await s.api("input", {
        version: dial.version,
        revision: dial.handsets.revision,
        handset: "tv",
        x: 240,
        y: 518,
    });
    await s.until(() => ha.writes.length >= 3, "IR key", 2400);
    assert.deepEqual(ha.writes[2], {
        path: "/api/services/puck_ir/send_command",
        data: { entity_id: "infrared.wardrobe", device: "LG", command: "Up" },
    });
    console.log("JSON lamp button, lighting scene and LG IR fallback passed.");
    await s.stop();
    const flash = s.flash;
    const file = "home_assistant.jsonc";
    drive.set(file, Buffer.from(drive.get(file).toString().replace("switch.first", "switch.spare")));
    drive.set("home_assistant_token_entry.json", Buffer.from(JSON.stringify({ version: 1, token })));
    ha.devices["switch.spare"] = "on";
    await boot(flash);
    await sample("sub_a", "on");
    assert.equal(JSON.parse(drive.get("home_assistant_token_entry.json")).token, "");
    assert.equal(ha.writes.length, 3);
    console.log("USB replacement and reboot used the same assignment map with no service calls.");
    process.exit(0);
} catch (e) {
    console.error(e.message, s?.board.serial.slice(-900), ha.reads.length, ha.writes.length);
    process.exit(1);
}

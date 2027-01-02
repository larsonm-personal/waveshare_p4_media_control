// Test both US Panasonic handsets against a recording Home Assistant peer.
// The receiver reports the selected input. No player reports playback or power.
import assert from "node:assert/strict";
import { assistant, token } from "./assistant.mjs";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image] = process.argv.slice(2);
const ha = await assistant();
const denon = await receiver();
const peers = { "192.0.2.12:8123": ha.target, "192.0.2.10:8080": denon.target };
const room = await openRoom(folder, image, {
    route: (host, port) => peers[host + ":" + port],
});
const { board, api, advance, until } = room;
const destination = "infrared.wardrobe";
const frame = async () => (await api("state")).dial;

async function install(disc) {
    const { selected: previous } = await api("remote-settings", {});
    const selected = structuredClone(previous);
    selected.remotes.disc = disc;
    const before = ha.writes.length;
    await api("remote-settings", { previous, selected });
    await advance(650);
    assert.equal(ha.writes.length, before);
}

function checkUnknown(dial) {
    assert.equal(dial.nowPlaying.player, "Blu-ray");
    for (const field of ["app", "power", "state", "elapsed", "duration"])
        assert.equal(dial.nowPlaying[field], undefined, field);
}

async function exercise(map, device, menus, mode) {
    const commands = {
        home: "Home",
        back: "Return",
        cc: "Caption setup",
        previous: "Skip back",
        next: "Skip forward",
        power: "Power",
        eject: "Tray",
        ...menus,
    };
    const disc = { profile: map.id, revision: map.revision, mode, ir: { destination, device, commands } };
    const keys = new Map(map.buttons.map((b) => [b.id, b]));
    assert.equal(keys.size, device === "UB420" ? 46 : 34);
    assert.equal(keys.get("eject").ir_explicit_only, true);
    assert.deepEqual(
        ["top_menu", "popup_menu", "disc_menu"].filter((id) => keys.has(id)),
        Object.keys(menus),
    );

    async function press(id, blocked) {
        const { polygon } = keys.get(id);
        const center = (axis) => Math.round(polygon.reduce((sum, p) => sum + p[axis], 0) / polygon.length);
        const dial = await frame();
        const count = ha.writes.length;
        const lost = id === "next";
        if (lost) ha.control.loseReply = destination;
        const result = await api("input", {
            version: dial.version,
            revision: dial.handsets.revision,
            handset: "disc",
            x: center(0),
            y: center(1),
        });
        if (blocked) {
            assert.equal(result.dial.feedback.state, "blocked", id);
            assert.equal(result.dial.feedback.text, blocked, id);
            assert.equal(ha.writes.length, count);
            return;
        }
        await until(() => ha.writes.length > count, id, 2500);
        await advance(lost ? 1600 : 350);
        const after = await frame();
        assert.equal(after.feedback.id, result.receipt, id);
        assert.equal(after.feedback.state, lost ? "uncertain" : "sent", id);
        assert.deepEqual(
            ha.writes.slice(count),
            [
                {
                    path: "/api/services/puck_ir/send_command",
                    data: { entity_id: destination, device, command: commands[id] },
                },
            ],
            id,
        );
        checkUnknown(after);
    }

    const start = ha.writes.length;
    await install({ ...disc, mode: "ip_only" });
    checkUnknown(await frame());
    await press("home", "Disc keys need IR");
    await install(disc);
    await press("power", "Key disabled");
    await press("eject", "Key disabled");
    await press("status", "No IR command");
    const sequence = ["home", "back", ...Object.keys(menus), "cc", "previous", "next"];
    for (const id of sequence) await press(id);
    // Import a stale tray command alongside an ordinary key override.
    const before = ha.writes.length;
    disc.overrides = { eject: { action: { action: "remote.key", key: "home" } } };
    await install(disc);
    await press("eject", "Tray IR not assigned");
    await advance(350);
    assert.equal(ha.writes.length, before);
    assert.deepEqual(
        ha.writes.slice(start).map((write) => write.data.command),
        sequence.map((id) => commands[id]),
    );
    console.log(device, "menu, CC, chapter keys and lost reply passed. No tray or power command.");
}

try {
    await until(() => board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    await room.operation("denon", { host: "192.0.2.10", model: "AVR-X3900H" });
    const origin = "http://192.0.2.12:8123";
    const attempt = "disc";
    await room.operation("switches", { origin, token, attempt, allow_http: true });
    const links = { origin, attempt, switches: { sub_a: "switch.first", sub_b: "switch.second" } };
    await room.operation("check-links", links);
    await room.operation("assign", links);
    const menu = await api("remote-settings", {});
    const byId = (id) => menu.profiles.find((p) => p.id === id);
    await exercise(
        byId("panasonic-n2qayb001206"),
        "UB420",
        { top_menu: "Top", popup_menu: "Pop-up" },
        "ip_first",
    );
    await exercise(byId("panasonic-n2qaya000217"), "UB450", { disc_menu: "Combined" }, "ir_only");
    assert.deepEqual(denon.state.writes, []);
    checkUnknown(await frame());
    console.log("No player power or playback inferred from the Blu-ray input or IR requests.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-540), ha.writes.slice(-1));
    process.exit(1);
}

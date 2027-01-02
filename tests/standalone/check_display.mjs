// Only the P4 touchscreen and knob change settings. Webmin commissions
// the disposable outlet peer and reads back the dial after each boot.
import assert from "node:assert/strict";
import { assistant, token } from "./assistant.mjs";
import { openRoom, password } from "./board.mjs";
import { inspect } from "./outage.mjs";

const [folder, image] = process.argv.slice(2);
const ha = await assistant();
const drive = new Map();
const display = "display.jsonc";
let room;
let reject = false;
let refused = 0;

async function boot(saved) {
    room = await openRoom(folder, image, {
        saved,
        drive,
        route: (host, port) => (host === "192.0.2.12" && port === 8123 ? ha.target : null),
        acceptWrite(files) {
            if (!reject || !files.has(display)) return true;
            ++refused;
            return false;
        },
    });
    await room.until(() => room.board.ready && room.board.serial.includes("Webmin ready"), "startup");
    await room.api("login", { password });
}

async function restart({ removeDisplay = false } = {}) {
    const identity = room.fingerprint;
    const saved = room.flash;
    assert.ok(identity && saved);
    await room.stop();
    if (removeDisplay) drive.delete(display);
    reject = false;
    const reads = ha.reads.length;
    await boot(saved);
    assert.equal(room.fingerprint, identity);
    const state = await inspect(
        room,
        "authenticated outlet read after reboot",
        (v) =>
            ha.reads.slice(reads).includes("/api/states/switch.first") &&
            v.readings.home_assistant?.sub_a?.state === "off",
    );
    assert.equal(state.remoteError, "");
    assert.equal(state.dial.scene, undefined);
    assert.deepEqual(state.sceneResults, []);
    assert.deepEqual(ha.writes, []);
}

async function tap(y, x = 233) {
    room.board.pointer({ x, y });
    room.board.pointer(null);
    await room.advance(520);
}

async function settings(screen, sleep) {
    if ((await room.api("dial")).dial.page === "network") await tap(411);
    await tap(411); // Home -> Scenes
    await tap(411, 299); // Scenes -> Settings
    const { dial } = await room.api("dial");
    assert.equal(dial.page, "settings");
    assert.equal(dial.scene, undefined);
    for (const label of [screen, sleep]) {
        assert.ok(
            dial.commands.some((row) => row[0] === "text" && row[4] === label),
            "Missing " + label,
        );
    }
}

try {
    await boot();
    const stock = drive.get(display);
    await room.advance(1100);
    await room.api("allow-pairing", { allow: true, password });
    const auth = { origin: "http://192.0.2.12:8123", attempt: "display" };
    await room.operation("switches", { ...auth, allow_http: true, token });
    const links = { ...auth, switches: { sub_a: "switch.first", sub_b: "switch.second" } };
    await room.operation("check-links", links);
    await room.operation("assign", links);
    await room.api("allow-pairing", { allow: false });

    await settings("1 min", "4 h");
    await tap(143);
    await tap(203);
    // Live changes save on release. Stay on Settings until both edits commit.
    await room.until(
        () => /"deep_sleep_after_minutes": 480\b/.test(drive.get(display).toString()),
        "saved timers",
    );
    const edited = drive.get(display);
    assert.match(edited.toString(), /"dark_after_seconds": 120\b/);
    assert.match(edited.toString(), /"deep_sleep_after_minutes": 480\b/);

    // Recover from private storage, then leave the stale USB copy in
    // place when the confirmed restore cannot export the factory values.
    await restart({ removeDisplay: true });
    await settings("2 min", "8 h");
    assert.deepEqual(drive.get(display), edited);
    room.board.turn(-24);
    await room.advance(850);
    reject = true;
    await tap(323); // Restore defaults
    const prompt = (await room.api("dial")).dial;
    assert.ok(prompt.commands.some((row) => row[0] === "text" && row[4] === "Restore defaults?"));
    assert.equal(refused, 0);
    assert.deepEqual(drive.get(display), edited);
    await tap(263); // Confirm
    await room.until(() => refused > 0, "refused display export");
    const restored = await inspect(room, "restore warning", (v) => /USB/.test(v.remoteError));
    assert.equal(restored.dial.scene, undefined);
    assert.deepEqual(restored.sceneResults, []);
    assert.deepEqual(drive.get(display), edited);
    await restart();
    await settings("1 min", "4 h");
    assert.deepEqual(drive.get(display), stock);
    assert.deepEqual(ha.writes, []);
    console.log(
        "Both timers survived reboot. Defaults replaced the stale USB copy. Login and outlet reads survived without a scene or switch write.",
    );
} finally {
    await room?.stop();
    ha.server.close();
}
process.exit(0);

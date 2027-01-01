// Exercise the live display timer on fresh flash. Use the public editor to
// compress the idle interval and observe the actual RGB565 frame.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";

const [folder, image] = process.argv.slice(2);
const { state, target } = await receiver();
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? target : undefined),
});
const { board, api, advance, until } = room;
const lit = () => board.pixels.some((byte) => byte);
const dial = async () => (await api("dial")).dial;
async function dark() {
    await until(() => !lit(), "black scanout after idle", 4300);
    const frame = await dial();
    assert.equal(frame.screenDark, true);
    return frame.version;
}
async function tap(x, y) {
    board.pointer({ x, y });
    board.pointer(null);
    await advance(400);
}
try {
    await until(() => board.serial.includes("Webmin ready"), "Webmin");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const info = await room.operation("denon", { host, model: "AVR-X3900H" });
    await api("volume-limit", { previous: info.volumeLimit, db: -40 });
    const config = (form) => api("configuration", form);
    const display = await config({ action: "open", section: "display" });
    const request = "shortScreenTimer";
    const edit = await config({
        action: "review",
        section: "display",
        revision: display.revision,
        request,
        draft: JSON.stringify({ ...display.data, dark_after_seconds: 2 }),
    });
    assert.equal(edit.state, "waiting");
    await tap(316, 350);
    assert.equal((await config({ action: "status", request })).state, "saved");
    await until(lit, "home restored");
    const before = await dial();
    assert.equal(before.page, "home");
    const asleep = await dark();
    assert.notEqual(asleep, before.version);
    await api("input", { version: before.version, gesture: "touch 233 411 233 411" }, 409);
    await tap(233, 411);
    assert.ok(lit());
    const awake = await dial();
    assert.equal(awake.page, "home");
    assert.ok(!awake.screenDark);
    assert.notEqual(awake.version, asleep);
    assert.deepEqual(state.writes, []);
    console.log(
        "Idle blacked the scanout. The stale Webmin tap was rejected and the local wake tap stayed on Home.",
    );

    await dark();
    board.powerKey();
    await until(lit, "PWR woke the dial", 1600);
    assert.equal((await dial()).page, "home");
    assert.deepEqual(state.writes, []);
    await dark();
    state.db = -47;
    const start = board.serial.length;
    board.turn(-1);
    await until(
        () => board.serial.slice(start).includes("Denon confirmed -47.5"),
        "one step from new level",
        3100,
    );
    assert.match(board.serial.slice(start), /Checking Denon before applying/);
    assert.ok(lit());
    assert.equal(state.writes.length, 1);
    assert.equal(state.db, -47.5);
    console.log("A wake turn used a fresh receiver reading and moved the new level by -0.5 dB once.");

    await dark();
    state.hold = true;
    board.turn(-1);
    await until(() => state.resume, "delayed main zone", 1000);
    state.input = "CD";
    state.hold = false;
    state.resume();
    await advance(1250);
    assert.equal(state.writes.length, 1);
    assert.equal((await api("state")).readings.denon.input, "CD");
    state.on = false;
    await api("refresh", {});
    await dark();
    assert.equal((await api("state")).readings.denon.on, false);
    board.turn(1);
    await advance(650);
    assert.ok(lit());
    assert.equal(state.writes.length, 1);
    console.log("A changed input cancelled the turn. Standby stayed off.");
    // The private reveal lives on a separate LVGL layer. Its local tap
    // must count as activity without leaking the password into the picture.
    await api("input", { version: (await dial()).version, page: "network" });
    await advance(900);
    const network = Buffer.from(board.pixels);
    const networkVersion = (await dial()).version;
    await tap(233, 289);
    assert.ok(lit() && !network.equals(board.pixels), "local password did not appear");
    await advance(900);
    assert.ok(lit(), "login tap did not restart the screen timer");
    const publicView = await dial();
    assert.equal(publicView.version, networkVersion);
    assert.ok(!JSON.stringify(publicView).includes(password));
    await dark();
    await tap(233, 289);
    assert.ok(network.equals(board.pixels), "wake tap revealed the password");
    console.log("The local password reset the idle timer and stayed hidden after wake.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-1550), state.writes);
    process.exit(1);
}

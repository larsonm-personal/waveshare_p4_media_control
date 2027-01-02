// Exercise the real display timer, lease teardown and Bluetooth dispatch.
// The independent radio peer responds to the firmware's reconnect requests.
import assert from "node:assert/strict";
import { openRoom, password } from "./board.mjs";
import { receiver } from "./receiver.mjs";
import { inputPanel } from "./hid_panel.mjs";
import { inspect } from "./outage.mjs";

const [folder, image] = process.argv.slice(2);
const { target, state } = await receiver();
state.input = "BT";
const host = "192.0.2.10";
const room = await openRoom(folder, image, {
    route: (address, port) => (address === host && port === 8080 ? target : undefined),
});
const { api, board, advance, until } = room;
const panel = inputPanel(room);
const { tap, save, attach, click, player, select, confirm } = panel;
let start = 0;
const trace = () => board.serial.slice(start);
function check(...expected) {
    const reports = [...trace().matchAll(/Player report (\d+ \d+ \w+)/g)].map((m) => m[1]);
    assert.deepEqual(reports, expected);
    start = board.serial.length;
}
const ready = () => inspect(room, "Phone route", (v) => v.dial.nowPlaying?.keys.includes("next"));
try {
    await until(() => board.serial.includes("Webmin ready"), "boot");
    await api("login", { password });
    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    await room.operation("denon", { host, model: "AVR-X3900H" });
    await api("allow-pairing", { allow: false });
    await save(1, 2);
    await select(1, 93, true);
    await player(5, 1, 0, 22, 0, 1, 0);
    await attach(10, 44, 2);
    await click(10, 0);
    await ready();
    check("21 0 true");

    await click(10, 8, "next");
    room.trial([0, 87, 0]);
    await until(() => trace().includes("route reset on network change"), "Wi-Fi down");
    await advance(500);
    await click(10, 8);
    await click(10, 0, "release");
    await click(10, 8, "next");
    await click(10, 0, "release");
    check("21 2 true", "21 0 true");
    await tap(233, 233);
    check();
    await tap(233, 233);
    await click(10, 8, "next");
    await click(10, 0, "release");
    check("21 1 true", "21 0 true", "21 2 true", "21 0 true");
    await tap(233, 411);
    await advance(400);
    await click(10, 8, "next");
    await click(10, 0, "release");
    check();
    await tap(233, 233);
    room.trial([0, 87, 1]);
    await until(() => trace().includes("Webmin ready"), "Wi-Fi restored", 10000);
    await api("login", { password });
    assert.equal((await ready()).dial.page, "home");
    check();
    console.log("Wi-Fi loss preserved both links. Local selection, exit and automatic return sent no key.");

    await advance(1100);
    await api("allow-pairing", { allow: true, password });
    const config = (form) => api("configuration", form);
    const display = await config({ action: "open", section: "display" });
    const request = "shortScreenTimer";
    const edit = await config({
        action: "review",
        section: "display",
        revision: display.revision,
        request,
        draft: JSON.stringify({ ...display.data, dark_after_seconds: 4 }),
    });
    assert.equal(edit.state, "waiting");
    await confirm();
    await api("allow-pairing", { allow: false });
    await advance(250);
    await attach(11, 44, 2);
    await click(11, 0);
    await click(11, 8, "next");
    await until(() => trace().includes("suspended for display sleep"), "sleep", 6000);
    check("21 2 true", "21 0 true");
    room.trial([0, 66, 3, 11, 44, 2, 7, 0, 8]);
    room.trial([0, 80, 5, 1, 0, 22, 0, 1, 0]);
    await advance(120);
    await tap(233, 233);
    await until(
        () => ["Input", "Player"].every((role) => trace().includes("HID reconnect " + role + " 1")),
        "fresh reconnect requests",
    );
    await attach(11, 44, 2, "rejected");
    await attach(12, 44, 2);
    await click(12, 8);
    await player(3, 1, 93, 1);
    await player(3, 2, 93, 1);
    await player(4, 2, 93, 7);
    await player(5, 1, 0, 22, 0, 1, 0);
    check();
    await player(5, 2, 0, 22, 0, 1, 0);
    await player(7, 1, 0);
    await click(11, 0);
    await click(12, 8);
    await click(12, 0);
    check("21 0 true");
    await click(12, 8, "next");
    await click(12, 0, "release");
    check("21 2 true", "21 0 true");
    console.log(
        "Wake retired both links. Stale callbacks and held input were silent. Neutral preceded one fresh tap.",
    );

    // Both links are live again. A remote touch at the local Forget
    // button must fail even with the latest controls from another login.
    const viewer = room.browser();
    await viewer("login", { password });
    await click(12, 8, "next");
    await panel.open();
    const manage = panel.title();
    await tap(233, 319);
    const prompt = panel.title();
    assert.ok(!prompt.equals(manage), "Forget prompt missing");
    assert.equal(trace().match(/HID trial release/g)?.length, 1);
    check("21 2 true", "21 0 true");
    for (const name of ["state", "dial"]) {
        const view = await viewer(name);
        assert.ok(!/Saved clicker|Forget input/.test(JSON.stringify(view)), "Private input panel escaped");
        await viewer("input", { version: view.dial.version, gesture: "touch 316 350 316 350" }, 409);
        assert.ok(prompt.equals(panel.title()), "Webmin changed the local confirmation");
    }
    await confirm();
    assert.ok(!prompt.equals(panel.title()), "Local confirmation ignored");
    await panel.done();
    await panel.page("home");
    await ready();
    await click(12, 0);
    await click(12, 8);
    await attach(13, 44, 2, "rejected");
    await click(13, 0);
    await click(13, 8);
    check();
    await tap(233, 233);
    check("21 1 true", "21 0 true");
    console.log("Forget required local confirmation. Retired clicker silent, phone still usable by touch.");
    process.exit(0);
} catch (error) {
    console.error(error, board.serial.slice(-1600));
    process.exit(1);
}

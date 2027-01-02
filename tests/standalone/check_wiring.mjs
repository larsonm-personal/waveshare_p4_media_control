// No guest or wall-clock waits. Drive a real loopback receiver, then step
// the HDMI links independently of the firmware's scene and guard decisions.
import assert from "node:assert/strict";
import { get } from "node:http";
import { receiver } from "./receiver.mjs";
import { controls } from "../../desktop/firmware/host/controls.mjs";
import { wiring } from "../../desktop/firmware/host/wiring.mjs";

let time = 0;
let notify = () => assert.fail("Unexpected control before wiring");
const denon = await receiver((action, source, intent) => {
    if (action === "control") notify(source, intent);
});
const tv = {
    state: { power: "Active", appId: "com.webos.app.hdmi1" },
    reportPower(on) {
        this.state.power = on ? "Active" : "Standby";
    },
    reportApp(id) {
        this.state.appId = id;
    },
};
const remote = {
    state: { on: true },
    reportPower(on) {
        this.state.on = on;
    },
};
const channels = { "switch.rack_b": "on" };
const peers = { denon, tv, remote, channels };
const panel = controls({ ...peers, cast: { control: {} }, music: {} });
const effects = [];
const cable = wiring(
    peers,
    (target, value) => effects.push([target, value]),
    () => time,
);
notify = cable.changed;
const view = cable.snapshot;
function step(ms) {
    time += ms;
    cable.advance();
    return view();
}
function press(name, key) {
    assert.ok(panel.press(name, key));
    cable.changed("remote");
}
function set(key, value = true) {
    assert.ok(cable.configure(key, value));
}
async function select(input) {
    await new Promise((resolve, reject) => {
        const path = "/goform/formiPhoneAppDirect.xml?SI" + input;
        const request = get({ ...denon.target, path, agent: false }, (res) => {
            res.resume();
            res.on("end", resolve);
        });
        request.on("error", reject);
    });
    assert.equal(denon.state.input, input);
}
try {
    assert.equal(cable.configure("__proto__", true), false);
    assert.equal(cable.configure("picture", "unknown"), false);
    assert.equal(cable.configure("tvToDenon", "false"), false);
    assert.deepEqual(view().video, ["Disc", "Denon BD", "HDMI 1", "TV"]);
    press("tv", "home");
    assert.equal(step(1000).pending, 0);
    assert.equal(denon.state.input, "BD");
    set("followReceiver");
    set("followTV");
    set("picture", "delayed");
    await select("MPLAY");
    assert.equal(step(199).video[0], "TV app");
    assert.equal(step(1).picture, "Syncing");
    assert.equal(step(1000).picture, "Syncing");
    set("linkToShield");
    assert.equal(step(999).picture, "Syncing");
    set("linkToShield", false);
    assert.equal(step(1).picture, "Picture");
    assert.deepEqual(view().video, ["Shield", "Denon MPLAY", "HDMI 1", "TV"]);
    press("denon", "disc");
    assert.equal(step(2000).video[2], "HDMI 1");
    set("discOutlet", "switch.rack_b");
    press("assistant", "switch.rack_b");
    assert.equal(view().picture, "Disc off");
    assert.deepEqual(view().audio, []);
    press("assistant", "switch.rack_b");
    assert.equal(step(2000).picture, "Picture");
    set("picture", "absent");
    assert.equal(step(60000).picture, "No picture");
    assert.deepEqual(view().audio, ["Disc", "Denon BD"]);
    press("tv", "home");
    assert.deepEqual(step(200).audio, ["TV", "HDMI 1 eARC", "Denon TV"]);
    assert.equal(view().picture, "Picture");
    set("arc", "none");
    assert.deepEqual(view().audio, []);
    console.log("Receiver command, TV app, two sources, switched outlet, picture delay and loss passed.");

    set("layout", "direct");
    set("picture", "immediate");
    press("tv", "hdmi1");
    assert.deepEqual(step(200).video, ["Shield", "HDMI 1", "TV"]);
    assert.deepEqual(view().audio, ["TV", "HDMI 2 ARC", "Denon TV"]);
    await select("SAT/CBL");
    step(200);
    assert.deepEqual(view().video, ["Roku", "Denon SAT/CBL", "HDMI 2", "TV"]);
    press("tv", "power");
    await select("BT");
    assert.deepEqual(step(5000).audio, ["Phone", "Bluetooth", "Denon BT"]);
    assert.equal(view().picture, "TV off");
    assert.equal(remote.state.on, true);
    press("tv", "power");
    set("layout", "receiver");
    set("tvToDenon");
    set("denonToTv");
    set("linkToShield");
    set("shieldToLink");
    effects.length = 0;
    press("tv", "power");
    assert.equal(step(199).pending, 1);
    assert.equal(step(1).pending, 1);
    assert.equal(step(200).pending, 0);
    assert.deepEqual(effects, [
        ["denon", false],
        ["shield", false],
    ]);
    step(60000);
    assert.equal(effects.length, 2);
    press("shield", "power");
    assert.equal(step(60000).pending, 0);
    assert.deepEqual(effects.slice(2), [
        ["denon", true],
        ["tv", true],
    ]);
    assert.equal(
        new Set(
            view()
                .history.slice(-3)
                .map((e) => e.id),
        ).size,
        1,
    );
    console.log("Phone audio with TV off, ARC, CEC standby and reverse wake settled without echoes.");

    // The newest physical choice wins, including against a pending command.
    press("tv", "home");
    await select("BD");
    step(100);
    press("tv", "hdmi2");
    step(1000);
    assert.equal(tv.state.appId, "com.webos.app.hdmi2");
    assert.equal(denon.state.input, "TV");
    assert.equal(view().pending, 0);
    for (let i = 0; i < 500; i++) {
        press("denon", i % 2 ? "disc" : "player");
        step(1);
        assert.ok(view().pending <= 1);
    }
    step(5000);
    assert.equal(view().pending, 0);
    assert.equal(view().history.length, 32);
    assert.equal(view().video[0], "Disc");
    console.log("Conflicting app and source changes converged. Trace and queue stayed bounded.");
} finally {
    cable.close();
    panel.close();
    denon.close();
}

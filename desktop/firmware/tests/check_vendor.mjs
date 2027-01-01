// hardware.vendor supplies one verified, disposable flash image on stdin.
// Exercise the vendor's own drivers through the same ROM and wires as the puck.
import assert from "node:assert/strict";
import { openPuck } from "../emulator/open.mjs";

const [folder, example] = process.argv.slice(2);
// Only the QMI8658 registers used by Waveshare's 10_qmi8658 program.
// Start with a wrong part, then reconnect a device reporting +1g on Z.
const imu = {
    connected: true,
    who: 0,
    register: 0,
    writes: [],
    samples: 0,
    axes: [0, 0, 4096],
    transfer({ write, readLen }) {
        if (write.length) this.register = write[0];
        if (write.length === 2) this.writes.push([...write]);
        if (!readLen) return new Uint8Array();
        if (this.register === 0 && readLen === 1) return Uint8Array.of(this.who);
        assert.equal(this.register, 0x35);
        assert.equal(readLen, 6);
        ++this.samples;
        const data = Buffer.alloc(6);
        this.axes.forEach((value, index) => data.writeInt16LE(value, index * 2));
        return data;
    },
};
const extraI2c = example === "10_qmi8658" ? [[0x6b, imu]] : [];
const { chip, board } = await openPuck(folder, 0, { extraI2c });
const bootPin = 35;

function waitFor(report) {
    for (let i = 0; i < 80 && !board.serial.includes(report); ++i) {
        board.advance(50);
        assert.doesNotMatch(board.serial, /\bFAIL |Guru Meditation|abort\(\)/);
    }
    assert.ok(board.serial.includes(report), "Missing " + report);
}

function systemInfo() {
    waitFor("PASS system information read completed");
    assert.match(board.serial, /Board Manager: esp32_p4_knob_touch_amoled_1_75 /);
    assert.match(board.serial, /Flash total: 33554432 bytes/);
    assert.match(board.serial, /PSRAM available: 33554432 bytes/);
    const heap = board.serial.match(/Internal heap\/SRAM total\/free\/min: (\d+) \/ (\d+) \/ (\d+) bytes/);
    assert.ok(heap);
    const [total, free, minimum] = heap.slice(1).map(Number);
    assert.ok(total >= free && free >= minimum && minimum > 0);
    console.log("Virtual internal heap (total, free, minimum)", total, free, minimum);
}

function buttons() {
    waitFor("READY press BOOT and PWR/GPIO2 independently");
    chip.gpio_set_input(bootPin, false);
    board.advance(100);
    chip.gpio_set_input(bootPin, true);
    board.advance(100);
    board.powerKey();
    board.advance(200);
    const events = [
        ...board.serial.matchAll(/02_buttons: (.+ GPIO\d+ (?:PRESS|RELEASE) level=\w+ count=\d+)/g),
    ];
    assert.deepEqual(
        events.map((e) => e[1]),
        [
            "BOOT GPIO35 PRESS level=LOW count=1",
            "BOOT GPIO35 RELEASE level=HIGH count=1",
            "PWR/GPIO2 GPIO2 PRESS level=LOW count=1",
            "PWR/GPIO2 GPIO2 RELEASE level=HIGH count=1",
        ],
    );
}

function switches() {
    waitFor("IRQ TEST: GPIO20/GPIO21 any-edge");
    // A short pulse should add two raw edges but no settled activation.
    const start = chip.emulated_us();
    chip.gpio_set_input(20, false);
    // A normal 80k batch can skip to the settle timer while the CPU idles.
    board.serial += chip.run_batch(2000) || "";
    board.drain();
    chip.gpio_set_input(20, true);
    assert.ok(chip.emulated_us() - start < 2000);
    board.advance(10);
    board.turn(3);
    board.turn(-2);
    waitFor("IRQ STATUS");
    assert.match(board.serial, /IRQ STATUS GPIO20=HIGH falling=3 raw=8 GPIO21=HIGH falling=2 raw=4/);
}

function motion() {
    waitFor("unexpected WHO_AM_I=0x00 at 0x6b");
    assert.equal(imu.writes.length, 0);
    assert.equal(imu.samples, 0);
    imu.who = 5;
    waitFor("QMI8658 online addr=0x6b WHO_AM_I=0x05");
    // Auto-increment, 8g scale and accelerometer enable.
    assert.deepEqual(imu.writes, [
        [2, 0x40],
        [3, 0x23],
        [8, 1],
    ]);
    function readAxes(axes) {
        imu.axes = axes;
        const previous = imu.samples;
        for (let i = 0; i < 6; i++) board.advance(50);
        assert.ok(imu.samples > previous);
        // The values row excludes the changing sample number and chart.
        return Buffer.from(board.pixels.subarray(340 * 466 * 2, 362 * 466 * 2));
    }
    const flat = readAxes([0, 0, 4096]);
    const tilted = readAxes([-4096, 0, 0]);
    assert.ok(!flat.equals(tilted), "No acceleration change on the display");
    assert.ok(flat.equals(readAxes([0, 0, 4096])), "Level reading did not return");
}

function display() {
    const pixel = (x, y) => {
        const i = 2 * (y * 466 + x);
        return board.pixels[i] | (board.pixels[i + 1] << 8);
    };
    const tap = (x, y) => {
        board.pointer({ x, y });
        board.pointer(null);
        board.advance(150);
    };
    // Let the color timer run. A press and its release can each advance a
    // different phase in this diagnostic, skipping a frame we want to see.
    for (const [name, color] of [
        ["red", 0xf800],
        ["green", 0x07e0],
        ["blue", 0x001f],
    ]) {
        waitFor("phase " + name);
        board.advance(100);
        assert.equal(pixel(233, 233), color, name);
    }
    waitFor("READY white touch drawing page");
    board.advance(100);
    const dots = [
        [233, 233],
        [12, 233],
        [453, 233],
    ];
    for (const [x, y] of dots) {
        assert.equal(pixel(x, y), 0xffff);
        tap(x, y);
        assert.notEqual(pixel(x, y), 0xffff);
        assert.ok(board.serial.includes(" x=" + x + " y=" + y));
    }
    tap(362, 50);
    waitFor("touch dots cleared");
    for (const [x, y] of dots) assert.equal(pixel(x, y), 0xffff);
}

try {
    switch (example) {
        case "01_system_info":
            systemInfo();
            board.powerCycle();
            systemInfo();
            break;
        case "02_buttons":
            buttons();
            break;
        case "07_limit_switches":
            switches();
            break;
        case "10_qmi8658":
            motion();
            break;
        case "11_display_touch":
            display();
            break;
        case "15_lvgl_demo_v9": {
            waitFor("LVGL task started successfully");
            for (let i = 0; i < 40 && !board.ready; ++i) board.advance(50);
            assert.ok(board.ready, "No visible LVGL frame");
            const frame = Buffer.from(board.pixels);
            for (let i = 0; i < 40 && frame.equals(board.pixels); ++i) board.advance(50);
            assert.ok(!frame.equals(board.pixels), "No change after first LVGL frame");
            break;
        }
        default:
            throw new Error("Unknown diagnostic " + example);
    }
    console.log("ESP-EMU passed", example);
} catch (error) {
    console.error(board.serial.slice(-1200));
    throw error;
} finally {
    chip.free();
}

// One ROM boot per running puck. The host supplies observations and forwards
// inputs. Only the ESP application returns view commands and device actions.
import { createInterface } from "node:readline";
import { openPuck } from "./open.mjs";

// The emulator prints boot diagnostics through console.log. Reserve stdout
// exclusively for one request/reply stream with the equipment host.
console.log = console.error;
const reply = (text) => process.stdout.write(text + "\n");
const [folder, image, remotes] = process.argv.slice(2);
const { chip, board } = await openPuck(folder, image, { remotes });
const encoder = new TextEncoder();

function receive() {
    for (let count = 0; count < 2000; ++count) {
        const end = board.serial.indexOf("\n");
        if (end >= 0) {
            const line = board.serial.slice(0, end).trimEnd();
            board.serial = board.serial.slice(end + 1);
            if (line.startsWith("PUCK ")) return line.slice(5);
            if (line) console.error(line);
        } else board.advance(4);
    }
    throw Error("No UART reply from the puck");
}

if (receive() !== "ready media_puck") throw Error("Unexpected firmware");
reply('{"ready":true}');

function transact(request) {
    // Use ASCII for the bytes going into the console, including user labels.
    const text = JSON.stringify(request).replace(
        /[\x80-\uffff]/g,
        (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"),
    );
    for (let offset = 0; offset < text.length; offset += 96) {
        const last = offset + 96 >= text.length;
        const chunk = text.slice(offset, offset + 96);
        chip.uart_input(encoder.encode((last ? "=" : "+") + chunk + "\n"));
        const line = receive();
        if (last) return JSON.parse(line);
        if (line !== "+") throw Error("UART framing error");
    }
    throw Error("Empty UART request");
}

function physical(gesture) {
    const [verb, ...args] = gesture.split(" ");
    const [x, y, u, v] = args.map(Number);
    if (verb === "turn" && args.length === 1 && Number.isInteger(x) && Math.abs(x) <= 6) {
        board.turn(x);
        board.advance(210);
    } else if (
        verb === "touch" &&
        args.length === 4 &&
        [x, y, u, v].every((n) => Number.isInteger(n) && n >= 0 && n < 466)
    ) {
        board.pointer({ x, y });
        if (x !== u || y !== v) board.pointer({ x: u, y: v });
        board.pointer(null);
    } else throw Error("Invalid physical input");
    // Wait for the actual touch reports. A normal tap needs only two, while
    // a drag or a slow display refresh can hold up the release.
    if (verb === "touch") {
        const deadline = chip.emulated_us() + 2000000;
        while (board.queue.length || board.touch.unread) {
            if (chip.emulated_us() > deadline) throw Error("Touch controller did not release");
            board.advance(8);
        }
        board.advance(12);
    }
}

// Keep the board clock moving between host transactions. Limit catch-up
// after a sleeping laptop, and let EOF on the parent pipe end this process.
let last = performance.now();
setInterval(() => {
    const now = performance.now();
    board.advance(Math.min(50, Math.floor(now - last)));
    last = now;
}, 40).unref();

// Charge real elapsed time between transactions (including HTTP), but use
// the chip clock for UART, LVGL and scanout. A busy PC can take seconds
// to emulate a fraction of a second of display work.
let repliedAt = performance.now();
let clock = 0;
const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of lines) {
    const request = JSON.parse(line);
    if (request.panel) {
        // The MIPI panel reports RGB565, little endian. No browser redraw here.
        reply(Buffer.from(board.pixels).toString("base64"));
        continue;
    }
    clock += performance.now() - repliedAt;
    const start = chip.emulated_us();
    if (request.physical) {
        physical(request.physical);
        delete request.physical;
    }
    request.now = Math.floor(clock + (chip.emulated_us() - start) / 1000);
    const frame = transact(request);
    // LVGL has drawn the frame. Give the emulated DSI link time to scan out.
    board.advance(80);
    clock += (chip.emulated_us() - start) / 1000;
    last = performance.now();
    frame.board = {
        frames: board.frames,
        touches: board.touch.reads,
        pulses: board.pulses,
        uptime: Math.floor(chip.emulated_us() / 1000),
    };
    reply(JSON.stringify(frame));
    repliedAt = performance.now();
}

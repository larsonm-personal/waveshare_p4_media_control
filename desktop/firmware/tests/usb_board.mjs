// Headless fixture for check_usb.py. A test can operate the actual touch surface.
// The upload transport itself can only put bytes on the virtual cable.
import assert from "node:assert/strict";
import { createInterface } from "node:readline";
import { openBoard } from "./test_board.mjs";

const { chip, board, wait, tap } = await openBoard(process.argv.slice(2));
board.allowRestart = true;

function take(pattern, limit = 12000, step = 50) {
    for (let elapsed = 0; elapsed <= limit; elapsed += step) {
        const match = board.serial.match(pattern);
        if (match) {
            board.serial = board.serial.slice(match.index + match[0].length);
            return match[1];
        }
        if (/OTA error|Guru Meditation|abort\(\)/.test(board.serial)) break;
        wait(step);
    }
    throw Error("Missing " + pattern + "\n" + board.serial.slice(-500));
}

function control(command, data) {
    switch (command) {
        case "arm":
            take(/OTA state menu/);
            wait(200);
            tap(233, 245);
            take(/OTA state armed/);
            chip.uart_input(Buffer.from("cable\n"));
            take(/OTA bulk ready/);
            return "ready";
        case "out":
            chip.uart_input(Buffer.from(data, "hex"));
            return "";
        case "in":
            return take(/OTA bulk ([a-f0-9]+)\r?\n/, 6000, 2);
        case "approve":
        case "cancel":
        case "expire":
            take(/OTA state review/);
            wait(300);
            assert.doesNotMatch(board.serial, /OTA bulk |OTA state installing|OTA confirmed/);
            if (command === "expire") wait(120000);
            else tap(command === "approve" ? 233 : 310, command === "approve" ? 401 : 342);
            return "";
        case "back": {
            const error = take(/OTA error (.+)\r?\n/);
            wait(250);
            tap(233, 337);
            return error;
        }
        case "boot": {
            const build = take(/OTA boot \S+ (\w+) ota_\d pending=1/);
            take(/OTA confirmed/);
            return build;
        }
        default:
            throw Error("Unknown test command");
    }
}

try {
    const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
    for await (const line of input) {
        const [command, data] = line.split(" ");
        process.stdout.write("USB " + control(command, data) + "\n");
    }
} finally {
    chip.free();
}

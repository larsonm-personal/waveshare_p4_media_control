import assert from "node:assert/strict";
import { openBoard } from "../test_board.mjs";

const { chip, board, wait, tap, restart, scrollToEnd } = await openBoard(process.argv.slice(2));
const command = (s) => chip.uart_input(new TextEncoder().encode(s + "\n"));
function until(predicate, label) {
    for (let i = 0; i < 300; ++i) {
        if (predicate()) return;
        if (/OTA error|Guru Meditation|abort\(\)|assert failed/.test(board.serial)) break;
        wait(50);
    }
    throw Error("Missing " + label + "\n" + board.serial.slice(-1100));
}
const see = (pattern) => until(() => pattern.test(board.serial), pattern);
const frames = () => [...board.serial.matchAll(/^OTA live (.+)$/gm)];
function expectFrame(action, pattern) {
    const start = frames().length;
    const screen = Buffer.from(board.pixels);
    action();
    until(
        () =>
            frames()
                .slice(start)
                .some((match) =>
                    JSON.parse(match[1]).some((cmd) => cmd[0] === "text" && pattern.test(cmd[4])),
                ),
        pattern,
    );
    wait(150);
    assert.ok(!screen.equals(board.pixels), "Panel should also change for " + pattern);
}
const inputVersion = () => [...board.serial.matchAll(/^OTA input-version (\d+)/gm)].at(-1)[1];
function send(gesture, status = 204, version = inputVersion()) {
    const start = board.serial.length;
    command("input " + version + " " + gesture);
    until(() => board.serial.slice(start).includes("OTA input-status "), gesture);
    assert.ok(
        board.serial.slice(start).includes("OTA input-status " + status),
        board.serial.slice(start, start + 180),
    );
}
function share(control = false) {
    see(/OTA state menu/);
    wait(180);
    tap(233, 183);
    see(/OTA state login/);
    command("login pc");
    see(/OTA state armed/);
    wait(200);
    assert.equal(frames().length, 0);
    tap(233, control ? 238 : 296);
    see(/OTA state live/);
    see(/^OTA live .*Shield/m);
    assert.equal(inputVersion() !== "0", control);
}

export {
    chip,
    board,
    wait,
    tap,
    restart,
    scrollToEnd,
    command,
    until,
    see,
    frames,
    expectFrame,
    inputVersion,
    send,
    share,
};

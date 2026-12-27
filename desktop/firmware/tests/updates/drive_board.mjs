// Exercise the drive through the dial and virtual PC. Each test decides
// what to copy and which files or flash ranges to compare.
import { openBoard } from "../test_board.mjs";

export async function openDriveBoard([emulator, image, remotes]) {
    const puck = await openBoard([emulator, image], [], remotes);
    const { chip, board, wait, tap } = puck;
    const command = (line) => chip.uart_input(new TextEncoder().encode(line + "\n"));

    function see(pattern) {
        for (let i = 0; i < 500; ++i) {
            if (pattern.test(board.serial)) return;
            if (/OTA error|Guru Meditation|abort\(\)|assert failed/.test(board.serial)) break;
            wait(50);
        }
        throw Error("Missing " + pattern + "\n" + board.serial.slice(-900));
    }

    function selectDrive(expected = /OTA state armed 2 USB drive/) {
        see(/OTA state menu/);
        wait(180);
        board.serial = "";
        tap(233, 307);
        see(expected);
    }

    function readHandsets() {
        board.serial = "";
        command("handsets");
        see(/OTA host listed handsets/);
        wait(100);
        const files = {};
        for (const [, path, attributes] of board.serial.matchAll(
            /^OTA host (\S+\/\S+) ((?:ro|rw) \d+ \d+)$/gm,
        ))
            files[path] = attributes;
        return files;
    }

    return { ...puck, command, see, selectDrive, readHandsets };
}

import assert from "node:assert/strict";
import { openPuck } from "../emulator/open.mjs";
import { nativeTrace } from "../shared/native.mjs";
import { RoomMemory } from "../emulator/room_memory.mjs";

// Both dial modes boot through the same peripheral models. Only the native
// reference receives scripted page inputs. The board reads touch and GPIO.
export async function openBoard(args, options = [], remotes) {
    const [folder, image, native] = args;
    if (!image) throw new Error("Expected ESP_EMU_DIR MERGED_IMAGE [DIAL_TRACE_EXE]");
    const { chip, board } = await openPuck(folder, image, { peer: (chip) => new RoomMemory(chip), remotes });
    // Replay the same gestures through the native fixture. Compare after each
    // completed action, allowing the board's LVGL timer to schedule its own draws.
    const commands = [],
        samples = [];
    function restart() {
        board.restart();
        commands.length = samples.length = 0;
    }
    function sample(...inputs) {
        commands.push(...inputs);
        samples.push({ index: commands.length, pixels: Buffer.from(board.pixels) });
    }
    function compareNative() {
        if (!native) return;
        const { frames, trace } = nativeTrace(native, [...options, ...commands]);
        const size = board.pixels.length;
        assert.equal(frames.length, (commands.length + 1) * size, "Rebuild the native display trace");
        for (const { index, pixels } of samples) {
            const frame = frames.subarray(index * size, (index + 1) * size);
            if (!frame.equals(pixels)) {
                const first = pixels.findIndex((value, i) => value !== frame[i]) >> 1;
                const x = first % 466;
                const y = Math.floor(first / 466);
                const recent = trace.slice(Math.max(0, index - 5), index + 1).join("\n");
                assert.fail(`Panel differs at step ${index}, pixel (${x}, ${y})\n${recent}`);
            }
        }
        console.log("Matched %d native frames pixel for pixel.", samples.length);
    }
    const wait = (ms) => {
        for (; ms > 0; ms -= 125) board.advance(Math.min(ms, 125));
    };
    function tap(x, y, settleTicks = 0) {
        board.pointer({ x, y });
        board.pointer(null);
        wait(400 + settleTicks * 125);
        sample("t " + x + " " + y, ...Array(settleTicks).fill("w"));
    }
    function scrollToEnd() {
        // Hosts expose different Settings sections. Drive past the last row and
        // let the firmware clamp the list before tapping Save or Restore.
        board.turn(-24);
        wait(900);
    }
    return { chip, board, wait, tap, sample, compareNative, restart, scrollToEnd };
}

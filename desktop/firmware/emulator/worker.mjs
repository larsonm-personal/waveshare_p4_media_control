/* global PuckBoard, RoomMemory, UpdateFault, WasmEmulator, boot, breakBoot, initSync, protocol, restoreSerial, sendFile, sendPassword, serialRanges, unpackFrame */

// pack.mjs supplies the unmodified ESP-EMU modules, boot() and PuckBoard.
let board,
    recoveryImage,
    updateFault,
    timer,
    paused = false,
    lastFrame = 0,
    lastReport = 0;

function publish(force) {
    const ms = Math.floor(board.chip.emulated_us() / 1000);
    const changed = board.frames !== lastFrame;
    if (!force && !changed && !board.serial && ms - lastReport < 200) return;
    lastReport = ms;
    lastFrame = board.frames;
    const pixels = changed && board.ready ? board.pixels.slice() : null;
    self.postMessage(
        {
            ms,
            paused,
            pixels,
            ready: board.ready,
            frames: board.frames,
            serial: board.serial,
            reads: board.touch.reads,
            pulses: board.pulses,
            queued: board.queue.length,
        },
        pixels ? [pixels.buffer] : [],
    );
    board.serial = "";
}

function advance(ms) {
    board.advance(ms);
    if (updateFault?.apply(board)) lastFrame = lastReport = 0;
    publish(paused);
}

function run() {
    const start = performance.now();
    try {
        advance(16);
        timer = setTimeout(run, Math.max(0, 16 - (performance.now() - start)));
    } catch (error) {
        publish(true);
        self.postMessage({ error: String(error) });
    }
}

self.onmessage = ({ data }) => {
    if (data.wasm) {
        initSync({ module: data.wasm });
        const chip = boot(WasmEmulator, data.firmware);
        board = new PuckBoard(chip, protocol, unpackFrame, data.updates ? new RoomMemory(chip) : null);
        board.allowRestart = data.updates;
        if (data.updates) {
            if (data.observed) board.uartPeer.seed(data.observed);
            recoveryImage = data.firmware;
            updateFault = new UpdateFault();
        }
        run();
    } else if (data.kind === "settings" && board.allowRestart) {
        // Only NVS, never the bootloader, OTA slots or simulated USB disk.
        const settings = board.chip.flash_state().slice(0x9000, 0x1d000);
        self.postMessage({ settings }, [settings.buffer]);
    } else if (data.kind === "breakBoot" && board.allowRestart) {
        clearTimeout(timer);
        updateFault.arm(null);
        paused = false;
        lastFrame = lastReport = 0;
        if (breakBoot(board, data.slot)) run();
        else self.postMessage({ bootFailed: true, serial: board.serial });
    } else if (data.kind === "recover" && board.allowRestart) {
        restoreSerial(board, recoveryImage, serialRanges);
        lastFrame = lastReport = 0;
        paused = false;
        run();
    } else if (data.kind === "testPassword" && board.allowRestart) {
        sendPassword(board.chip, data.bytes);
    } else if (data.kind === "file" && board.allowRestart) {
        updateFault.arm(data.fault);
        sendFile(board.chip, data.bytes, updateFault.mode ? "normal" : data.fault, data.action);
    } else if (data.kind === "restart" || data.kind === "powerCycle") {
        clearTimeout(timer);
        paused = false;
        lastFrame = lastReport = 0;
        updateFault?.arm(null);
        if (data.kind === "powerCycle") board.powerCycle();
        else board.restart();
        self.postMessage({ restarted: true });
        run();
    } else if (data.kind === "pause") {
        paused = !paused;
        if (paused) clearTimeout(timer);
        else run();
        publish(true);
    } else if (data.kind === "step" && paused) {
        advance(125);
    } else if (data.kind === "powerKey" && board.allowRestart) {
        board.powerKey();
    } else if (data.kind === "turn") {
        board.turn(data.steps);
    } else if (data.kind === "touch") {
        board.pointer(data.point);
    } else if (data.kind === "serial") {
        board.chip.uart_input(new TextEncoder().encode(data.line + "\n"));
    }
};

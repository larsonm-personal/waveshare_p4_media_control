/* global WasmEmulator, boot, initSync, step */

// pack.mjs places the ESP-EMU bindings and emulator.mjs in this module.
let dialChip, dialImage;
self.onmessage = ({ data }) => {
    try {
        if (data.wasm) {
            initSync({ module: data.wasm });
            dialImage = data.image;
        }
        if (!dialChip || data.command === "reset") {
            dialChip?.free();
            dialChip = boot(WasmEmulator, dialImage);
        }
        const frame = step(dialChip, data.command === "reset" ? "" : data.command);
        self.postMessage(frame, [frame.pixels.buffer]);
    } catch (error) {
        self.postMessage({ error: String(error) });
    }
};

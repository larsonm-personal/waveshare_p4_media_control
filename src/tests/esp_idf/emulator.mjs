// Runs in a Node check or a browser worker. Only step the chip when an
// input arrives, then pause at the next serial frame marker.
export function step(chip, command = "") {
    if (command) chip.uart_input(new TextEncoder().encode(command + "\n"));
    const deadline = Date.now() + 15000;
    let log = "";
    while (Date.now() < deadline && log.length < 20000) {
        const out = chip.run_batch(100000);
        if (!out) continue;
        log += out;
        const match = log.match(/DIAL (0x[\da-f]+) (\d+) ([^\r\n]+)\r?\n/i);
        if (match) {
            const address = Number(match[1]),
                size = Number(match[2]);
            if (size !== 466 * 466 * 2) throw new Error("Unexpected RGB565 size");
            const pixels = new Uint8Array(size);
            // ESP-EMU reads up to 4 KiB per call.
            for (let at = 0; at < size; at += 4096)
                pixels.set(chip.read_memory(address + at, Math.min(4096, size - at)), at);
            const ram = log.match(/RAM free=(\d+) low=(\d+) largest=(\d+)/);
            const heap = ram && { free: Number(ram[1]), low: Number(ram[2]), largest: Number(ram[3]) };
            const lines = Array.from(log.matchAll(/^OUTPUT ([^\r\n]+)/gm), (line) => line[1]);
            const switches = command
                ? undefined
                : Array.from(
                      log.matchAll(/^SWITCH (\d+) ([01]) ([^\r\n]+)/gm),
                      ([, slot, selected, label]) => ({ slot, selected: selected === "1", label }),
                  );
            return { state: match[3], pixels, heap, lines, switches };
        }
        if (/Guru Meditation|assert failed|abort\(\)|Returned from app_main/.test(log)) break;
    }
    throw new Error("No dial frame after " + (command || "boot") + "\n" + log.slice(-800));
}

// The mock equipment runs in Rust. Keep its last complete record outside
// the P4 between boots. The host never interprets fields or issues actions.
export class RoomMemory {
    saved = "";

    constructor(chip) {
        this.chip = chip;
        this.reset();
    }

    seed(observed) {
        // Match the P4's ASCII JSON so one character always occupies one FIFO byte.
        this.saved = JSON.stringify({ observed }).replace(
            /[\x80-\uffff]/g,
            (c) => "\\u" + c.charCodeAt(0).toString(16).padStart(4, "0"),
        );
    }

    reset() {
        this.partial = "";
        this.reply = "";
    }

    receive(output) {
        const lines = (this.partial + output).split("\n");
        this.partial = lines.pop();
        let log = "";
        for (const raw of lines) {
            const line = raw.trimEnd();
            if (line.startsWith("SIMROOM ")) {
                this.saved = line.slice(8);
            } else if (line === "SIMROOM?" || line === "SIMROOM+") {
                if (line === "SIMROOM?") this.reply = this.saved + "\n";
                // The P4 emits ASCII JSON and requests up to 64 bytes per turn.
                this.chip.uart_input(new TextEncoder().encode(this.reply.slice(0, 64)));
                this.reply = this.reply.slice(64);
            } else {
                log += raw + "\n";
            }
        }
        return log;
    }
}

// Fault injection follows the chip's UART, even in a background tab.
// Do not wait for a browser redraw or let the host choose a boot slot.
export class UpdateFault {
    arm(mode) {
        this.mode = ["midwrite", "cut", "touch"].includes(mode) ? mode : null;
        this.writing = false;
        this.partial = "";
    }

    apply(board) {
        const reason = this.observe(board.serial);
        if (!reason) return false;
        if (reason === "touch") {
            // OTA reset is emitted just after the board has reattached its
            // devices. The next reset will bring the controller back.
            board.touch.connected = false;
            board.serial += "OTA fault touch unavailable for this boot\n";
            return true;
        }
        const log = board.serial;
        board.powerCycle();
        board.serial = log + "\nOTA power cut " + reason + "\n";
        return true;
    }

    observe(chunk) {
        if (!this.mode || !chunk) return null;
        const lines = (this.partial + chunk).split(/\r?\n/);
        this.partial = lines.pop();
        for (const line of lines) {
            if (/^OTA (error|cancelled|state (menu|failed))\b/.test(line)) {
                this.arm(null);
                return null;
            }
            if (this.mode === "touch" && line === "OTA reset") return this.trip("touch");
            if (this.mode === "cut" && /^OTA boot .* pending=1$/.test(line))
                return this.trip("before confirmation");
            if (this.mode !== "midwrite") continue;
            // LAN and USB tool stream directly. The FAT drive first copies and
            // previews the file, then writes the app only after local approval.
            if (line.startsWith("OTA state "))
                this.writing = /^OTA state (receiving [01]|installing 2)\b/.test(line);
            const report = this.writing && line.match(/^OTA progress (\d+)$/);
            if (report && Number(report[1]) >= 50) return this.trip("during write at " + report[1] + "%");
        }
        return null;
    }

    trip(reason) {
        this.arm(null);
        return reason;
    }
}

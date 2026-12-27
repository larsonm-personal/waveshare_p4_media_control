/* exported bootHistory */

// A display of ROM, bootloader and application reports. It never reads flash
// or chooses the next slot. Keep recent boots when the raw log is cleared.
function bootHistory(list) {
    const labels = { POWERON: "Power on", SW_SYS_RESET: "Software reset", SW_CPU_RESET: "CPU reset" };
    let count = 0,
        row,
        pendingSlot;
    function begin(reset, mode) {
        const item = document.createElement("li");
        item.innerHTML =
            '<span class="sequence"></span><div><strong></strong><small></small></div>' +
            '<div><b>Starting...</b><code></code></div><div><output>ROM</output><span class="note"></span></div>';
        list.prepend(item);
        if (list.childElementCount > 12) list.lastChild.remove();
        list.scrollTop = 0;
        item.querySelector(".sequence").textContent = "#" + ++count;
        item.querySelector("strong").textContent = labels[reset] || "Reset";
        item.querySelector("small").textContent = reset;
        item.title = mode;
        row = {
            app: item.querySelector("b"),
            id: item.querySelector("code"),
            status: item.querySelector("output"),
            note: item.querySelector(".note"),
        };
    }

    function read(line) {
        const reset = line.match(/^rst:\S+ \(([^)]+)\),boot:\S+ \(([^)]+)\)/);
        if (reset) {
            begin(reset[1], reset[2]);
            return;
        }
        if (!row) return;
        const { app, id, status, note } = row;
        let match;
        if (line.startsWith("entry 0x")) status.textContent = "Bootloader";
        else if ((match = line.match(/boot: OTA app partition slot (\d+) is not bootable/))) {
            note.textContent += (note.textContent ? " | " : "") + "ota_" + match[1] + " rejected";
        } else if (line.includes("No bootable app partitions")) {
            app.textContent = "No app";
            status.textContent = "Boot failed";
            status.className = "interrupted";
        } else if ((match = line.match(/app_init: App version:\s+(\S+)/))) {
            app.textContent = "Version " + match[1];
            status.textContent = "App started";
        } else if ((match = line.match(/app_init: ELF file SHA256:\s+(\S+)/))) {
            id.textContent = match[1];
        } else if ((match = line.match(/^OTA boot (\S+) (\S+) (\S+) pending=(\d)/))) {
            app.textContent = match[1] + " | " + match[3];
            id.textContent = match[2];
            const checking = match[4] === "1";
            if (checking) status.textContent = "Checking";
            else if (pendingSlot && pendingSlot !== match[3]) status.textContent = "Rolled back";
            else status.textContent = note.textContent ? "Fallback" : "App started";
            pendingSlot = checking ? match[3] : undefined;
        } else if (line.startsWith("OTA confirmed ")) {
            pendingSlot = undefined;
            status.textContent = "Confirmed";
        } else if (line.includes("No LCD touch found on I2C bus")) {
            status.textContent = "Touch missing";
            status.className = "interrupted";
            note.textContent = "I2C probe failed";
        } else if (line.startsWith("OTA power cut ")) {
            status.textContent = "Power cut";
            status.className = "interrupted";
            note.textContent = line.slice("OTA power cut ".length);
        }
    }
    return {
        read,
        clear() {
            list.replaceChildren();
            row = pendingSlot = undefined;
        },
    };
}

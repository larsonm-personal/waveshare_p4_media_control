// A file on the mock PC. The P4's test hosts read sectors through the
// modeled SDMMC bus. No direct access to app flash or boot selection.
const attached = new WeakSet();
function attach(chip, bytes) {
    const disk = new Uint8Array(8 * 1024 * 1024);
    disk.set(bytes);
    if (attached.has(chip)) chip.sd_eject(); // A card survives a P4 reset.
    chip.sd_attach(disk, "slot=0,ro");
    attached.add(chip);
}

export function sendPassword(chip, bytes) {
    if (!bytes.length || bytes.length > 128) throw Error("Invalid test password length");
    attach(chip, Uint8Array.of(bytes.length, ...bytes));
    chip.uart_input(new TextEncoder().encode("login typed\n"));
}

export function sendFile(chip, bytes, fault = "normal", action = "file") {
    attach(chip, bytes);
    const declared = bytes.length + (fault === "short" ? 16 : 0);
    chip.uart_input(
        new TextEncoder().encode(action + " " + bytes.length + " " + declared + " " + fault + "\n"),
    );
}

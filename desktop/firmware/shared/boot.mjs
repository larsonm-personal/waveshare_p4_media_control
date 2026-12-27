// Both display hosts boot from the P4 ROM with the same PSRAM size.
export function boot(WasmEmulator, firmware) {
    const chip = new WasmEmulator("esp32p4");
    chip.set_psram_size(32 * 1024 * 1024);
    chip.load_default_rom();
    chip.set_boot_from_rom(true);
    chip.load_firmware(firmware);
    return chip;
}

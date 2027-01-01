#[cfg(feature = "network-trial")]
unsafe extern "C" {
    pub safe fn media_trial_lease(host: u8, mask: u8) -> bool;
    pub safe fn media_trial_time() -> bool;
}
#[cfg(feature = "board")]
unsafe extern "C" {
    pub fn bootloader_random_enable();
    pub safe fn esp_wifi_connect() -> i32;
    pub safe fn esp_wifi_disconnect() -> i32;
    pub safe fn media_wifi_clock() -> bool;
    pub fn media_wifi_ap(ssid: *const u8, sn: usize, pass: *const u8, pn: usize) -> bool;
    pub fn media_wifi_ap_read(ip: *mut u8, mask: *mut u8) -> bool;
    pub safe fn media_wifi_close_ap();
    pub fn media_wifi_start(
        ssid: *const u8,
        sn: usize,
        pass: *const u8,
        pn: usize,
        clock: u32,
    ) -> bool;
}
#[cfg(feature = "board")]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_wifi_lost() {
    super::wireless::lost();
}
#[cfg(feature = "emulator")]
unsafe extern "C" {
    pub fn esp_flash_read(chip: *mut std::ffi::c_void, buf: *mut u8, offset: u32, len: u32) -> i32;
    pub fn media_emu_seed(seed: *const u8, len: usize) -> bool;
    pub fn media_emu_start(
        address: *const u8,
        mask: *const u8,
        gateway: *const u8,
        epoch: u64,
    ) -> bool;
    pub fn media_emu_uart(buf: *mut u8, size: usize) -> i32;
    pub fn media_emu_receive(data: *mut u8, size: usize);
    pub fn printf(fmt: *const std::ffi::c_char, ...) -> i32;
}
#[cfg(feature = "emulator")]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_emu_packet(buf: *const u8, n: usize) -> bool {
    if buf.is_null() || !(1..=crate::device::emulator::MTU).contains(&n) {
        return false;
    }
    // SAFETY: lwIP owns a complete packet until this transmit returns.
    super::cable::transmit(unsafe { std::slice::from_raw_parts(buf, n) })
}

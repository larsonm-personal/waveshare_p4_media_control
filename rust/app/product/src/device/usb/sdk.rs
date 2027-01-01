use std::ffi::{c_char, c_void};
#[cfg(feature = "board")]
pub type Handle = *mut c_void;
unsafe extern "C" {
    pub fn media_fat_verify(part: *const c_void, address: usize) -> bool;
    pub fn media_fat_mount(format: bool) -> i32;
    pub fn media_fat_unmount(drive: i32);
    pub fn ff_diskio_get_pdrv_wl(drive: i32) -> u8;
    pub fn media_fat_stat(path: *const c_char, size: *mut usize) -> i32;
    pub fn media_fat_free(path: *const c_char, cluster: *mut usize) -> usize;
    pub fn media_fat_lock(path: *const c_char, locked: bool) -> bool;
}
#[cfg(feature = "board")]
unsafe extern "C" {
    pub fn media_usb_ids(ids: *mut u16);
    pub fn media_usb_mount() -> i32;
    pub fn wl_unmount(drive: i32) -> i32;
    pub fn media_usb_storage(drive: i32, storage: *mut Handle) -> bool;
    pub fn media_usb_returned(storage: Handle) -> bool;
    pub fn tinyusb_msc_delete_storage(storage: Handle) -> i32;
    pub fn tinyusb_msc_uninstall_driver() -> i32;
    pub fn media_usb_start(drive: bool, vid: u16, pid: u16, serial: *const c_char) -> bool;
    pub fn tinyusb_driver_uninstall() -> i32;
    pub fn media_usb_read(data: *mut u8, len: usize) -> usize;
    pub fn media_usb_send(data: *const u8, len: usize) -> usize;
    pub fn esp_efuse_mac_get_default(data: *mut u8) -> i32;
}
#[cfg(feature = "board")]
#[unsafe(no_mangle)]
extern "C" fn media_usb_sent(bytes: u32) {
    super::link::sent(bytes);
}
#[cfg(feature = "board")]
#[unsafe(no_mangle)]
unsafe extern "C" fn media_usb_event(kind: u32) {
    super::link::event(kind);
}

use std::ffi::{c_char, c_void};
pub(super) type Handle = *mut c_void;
unsafe extern "C" {
    pub fn media_ota_current(data: *mut u8);
    pub fn media_ota_chip(revision: *mut u16) -> u16;
    pub fn media_ota_slot(label: *mut c_char) -> bool;
    pub safe fn media_ota_pending() -> bool;
    pub fn media_ota_target(size: *mut usize) -> Handle;
    pub safe fn media_sha_begin() -> Handle;
    pub fn media_sha_write(ctx: Handle, data: *const u8, size: usize) -> bool;
    pub fn media_sha_snapshot(ctx: Handle, out: *mut u8) -> bool;
    pub fn media_sha_finish(ctx: Handle, out: *mut u8) -> bool;
    pub fn media_sha_drop(ctx: Handle);
    pub fn esp_ota_begin(part: Handle, length: usize, out: *mut u32) -> i32;
    pub fn esp_ota_write(writer: u32, bytes: *const u8, n: usize) -> i32;
    pub fn esp_ota_end(writer: u32) -> i32;
    pub fn esp_ota_abort(writer: u32) -> i32;
    pub fn esp_ota_set_boot_partition(part: Handle) -> i32;
    pub safe fn esp_ota_mark_app_valid_cancel_rollback() -> i32;
}

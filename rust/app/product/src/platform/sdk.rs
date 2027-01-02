//! Structures, macros and inline functions owned by the current ESP-IDF.
unsafe extern "C" {
    pub(super) fn esp_fill_random(dst: *mut u8, len: usize);
    pub fn media_storage_protected() -> bool;
    pub fn media_aead(
        encrypt: bool,
        key: *const u8,
        nonce: *const u8,
        context: *const u8,
        context_len: usize,
        input: *const u8,
        input_len: usize,
        output: *mut u8,
        capacity: usize,
    ) -> usize;
}
use std::ffi::{c_char, c_void};
#[cfg(all(feature = "emulator", feature = "live"))]
#[repr(C)]
pub struct EventConfig {
    pub max_fds: usize,
}
pub type Handle = *mut c_void;
unsafe extern "C" {
    pub fn media_data_partition(label: *const c_char, limits: *mut usize) -> Handle;
    pub fn esp_partition_read(part: Handle, offset: usize, data: *mut u8, size: usize) -> i32;
    pub fn esp_partition_erase_range(part: Handle, offset: usize, size: usize) -> i32;
    pub fn esp_partition_write(part: Handle, offset: usize, data: *const u8, size: usize) -> i32;
    pub fn media_heap(kind: u32, info: *mut u32);
    #[cfg(all(feature = "emulator", feature = "live"))]
    pub fn esp_vfs_eventfd_register(config: *const EventConfig) -> i32;
    pub fn esp_timer_get_time() -> i64;
    pub fn xTaskGetCurrentTaskHandle() -> Handle;
    pub fn uxTaskGetStackHighWaterMark(task: Handle) -> u32;
    #[cfg(feature = "timing")]
    pub fn pcTaskGetName(task: Handle) -> *const c_char;
    pub fn heap_caps_monitor_local_minimum_free_size_start() -> i32;
    pub fn heap_caps_monitor_local_minimum_free_size_stop() -> i32;
}
unsafe extern "C" {
    pub fn media_task_start(
        context: Handle,
        task: *const c_char,
        stack: u32,
        priority: u32,
    ) -> bool;
    pub fn media_task_wait(ms: u32) -> u32;
    pub fn media_task_pause(ms: u32);
    pub fn media_task_notify(task: Handle);
    pub fn esp_restart() -> !;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_task_entry(context: Handle) {
    // SAFETY: the task adapter gives this callback the original owned
    // context exactly once, and deletes the task on return.
    unsafe {
        super::task::run(context);
    }
}
unsafe extern "C" {
    pub fn media_mdns(context: Handle, service: *const c_char) -> bool;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_mdns_found(
    context: Handle,
    ip: *const u8,
    port: u16,
    instance: *const c_char,
    location: *const u8,
    n: usize,
    url: *const u8,
    m: usize,
) {
    use super::discovery::Service;
    use std::ffi::CStr;

    // SAFETY: media_mdns invokes this callback synchronously. Its result owns
    // these fields for this call. A missing TXT property is (NULL, 0).
    unsafe {
        let results = &mut *context.cast::<Vec<Service>>();
        let ip = *ip.cast::<[u8; 4]>();
        let instance = (!instance.is_null()).then(|| CStr::from_ptr(instance));
        let location = if n == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(location, n)
        };
        let url = if m == 0 {
            &[]
        } else {
            std::slice::from_raw_parts(url, m)
        };
        results.push(Service::from_query(ip, port, instance, location, url));
    }
}
unsafe extern "C" {
    pub fn media_dial_start(power: bool);
    pub fn media_dial_wait(ms: u32);
    pub fn media_dial_signal();
    pub fn media_dial_timers(display: Handle, period: u32, frame: u32) -> Handle;
    pub fn knob_board_prepare() -> i32;
    pub fn knob_board_display_start(config: Handle) -> Handle;
    pub fn knob_board_display_brightness_set(percent: i32) -> i32;
    pub fn knob_board_display_lock(timeout: i32) -> bool;
    pub fn knob_board_display_unlock();
    pub safe fn media_storage_init() -> i32;
    pub fn heap_caps_malloc_extmem_enable(limit: usize);
    pub fn lv_timer_ready(timer: Handle);
    #[cfg(feature = "timing")]
    pub fn media_lv_watch(display: Handle);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_dial_edge(step: i32) {
    super::controls::edge(step);
}
#[cfg(any(feature = "demo", feature = "board"))]
unsafe extern "C" {
    pub fn media_wifi_read(
        name: *mut c_char,
        ssid: *mut u8,
        address: *mut u8,
        mask: *mut u8,
        rssi: *mut i32,
    ) -> bool;
}

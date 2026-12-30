use super::portal::Headers;
use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
};
pub type Handle = *mut c_void;
unsafe extern "C" {
    pub fn media_sd_open() -> i32;
    pub fn media_sd_read(sector: usize, out: *mut u8, size: usize) -> bool;
    pub fn media_sd_close();
    pub fn media_bulk_read(out: *mut u8, size: usize) -> usize;
    pub fn media_fill_file(path: *const c_char, size: usize) -> bool;
}
unsafe extern "C" {
    pub fn media_test_network() -> bool;
    pub fn media_sim_client(url: *const c_char, ctx: Handle) -> Handle;
    pub fn media_peer_leaf(out: *mut u8, n: usize) -> usize;
    pub safe fn esp_get_free_heap_size() -> u32;
    pub static _binary_cacert_pem_start: c_char;
    pub static _binary_servercert_pem_start: c_char;
    pub static _binary_prvtkey_pem_start: c_char;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_sim_body(ctx: Handle, data: *const u8, len: usize) {
    if ctx.is_null() || data.is_null() || len > isize::MAX as usize {
        return;
    }
    // SAFETY: Client retains the Rc through cleanup. IDF delivers a
    // readable data chunk during this synchronous callback on its task.
    let (headers, bytes) = unsafe {
        (
            &*ctx.cast::<RefCell<Headers>>(),
            std::slice::from_raw_parts(data, len),
        )
    };
    headers.borrow_mut().body(bytes);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_sim_header(ctx: Handle, key: *const c_char, value: *const c_char) {
    if ctx.is_null() || key.is_null() || value.is_null() {
        return;
    }
    // SAFETY: the retained callback state is live on this task and IDF
    // supplies two terminated strings valid until this event returns.
    let (headers, name, value) = unsafe {
        (
            &*ctx.cast::<RefCell<Headers>>(),
            CStr::from_ptr(key),
            CStr::from_ptr(value),
        )
    };
    headers.borrow_mut().header(name, value);
}
unsafe extern "C" {
    pub fn media_virtual_station(ip: *const u8, mask: *const u8) -> bool;
    pub fn media_virtual_receive(data: *const u8, n: usize);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_mdns_question(data: *const u8, len: usize) -> bool {
    // SAFETY: ESP-NETIF borrows the packet for this callback only.
    !data.is_null() && super::discovery::question(unsafe { std::slice::from_raw_parts(data, len) })
}
#[unsafe(no_mangle)]
extern "C" fn media_mdns_answer() {
    super::discovery::answer();
}

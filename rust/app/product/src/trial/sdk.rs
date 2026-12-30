use std::ffi::{c_char, c_void};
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
    pub fn esp_http_client_set_header(
        client: Handle,
        name: *const c_char,
        value: *const c_char,
    ) -> i32;
    pub fn esp_http_client_delete_header(client: Handle, name: *const c_char) -> i32;
    pub fn esp_http_client_perform(client: Handle) -> i32;
    pub fn esp_http_client_open(client: Handle, len: i32) -> i32;
    pub fn esp_http_client_write(client: Handle, bytes: *const u8, len: i32) -> i32;
    pub fn esp_http_client_fetch_headers(client: Handle) -> i64;
    pub fn esp_http_client_get_status_code(client: Handle) -> i32;
    pub fn esp_http_client_read_response(client: Handle, bytes: *mut u8, len: i32) -> i32;
    pub fn esp_http_client_cleanup(client: Handle) -> i32;
    pub fn esp_get_free_heap_size() -> u32;
    pub fn media_http_method(client: Handle, post: bool) -> bool;
    pub static _binary_cacert_pem_start: c_char;
    pub static _binary_servercert_pem_start: c_char;
    pub static _binary_prvtkey_pem_start: c_char;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_sim_body(ctx: Handle, data: *const u8, len: usize) {
    unsafe {
        super::portal::body(ctx, data, len);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn media_sim_header(ctx: Handle, key: *const c_char, value: *const c_char) {
    unsafe {
        super::portal::header(ctx, key, value);
    }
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

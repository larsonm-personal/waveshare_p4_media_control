//! Link the physical Rust adapters to inert endpoints on the host only.
use crate::device::bluetooth::pairing::{Method, Request};
use hid_input::{Identity, media_keys::LinkId};
use std::sync::Mutex;

#[path = "player.rs"]
mod player;
#[path = "radio.rs"]
mod radio;
#[path = "sdk.rs"]
#[allow(dead_code)]
mod sdk;
use sdk::Callback;

struct Wake;
static WAKE: Wake = Wake;
impl Wake {
    fn signal(&self) {}
}

static SENT: Mutex<Vec<(u16, u16, u16, u8)>> = Mutex::new(Vec::new());

#[unsafe(no_mangle)]
extern "C" fn media_ble_notify(token: u16, handle: u16, attribute: u16, value: u8) -> bool {
    SENT.lock().unwrap().push((token, handle, attribute, value));
    true
}
#[unsafe(no_mangle)]
extern "C" fn media_ble_scan(_: u16) -> bool {
    true
}
#[unsafe(no_mangle)]
extern "C" fn media_ble_open(_: u16, _: *const u8, _: u8, _: bool) -> bool {
    true
}
#[unsafe(no_mangle)]
extern "C" fn media_ble_advertise(_: u16, _: *const u8, _: u8) -> bool {
    true
}
#[unsafe(no_mangle)]
extern "C" fn media_ble_stop(_: bool) {}
#[unsafe(no_mangle)]
extern "C" fn media_ble_confirm(_: bool, _: u16) -> bool {
    true
}
#[unsafe(no_mangle)]
extern "C" fn media_ble_bond(
    address: *const u8,
    kind: u8,
    remove: bool,
    identity: *mut u8,
) -> bool {
    if !identity.is_null() {
        // SAFETY: sdk::resolve supplies a six-byte address and seven-byte result.
        unsafe {
            identity.write(kind);
            std::ptr::copy_nonoverlapping(address, identity.add(1), 6);
        }
    }
    !remove
}

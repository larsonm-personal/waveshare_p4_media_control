//! Only owned, bounded projections cross from the SDK event tasks.
//! The generated header checks every function and event tag.
use super::*;
use crate::device::bluetooth::callbacks::Inbox;
use hid_input::{Identity, media_keys::LinkId};
use puck_profiles::Secret;

pub(super) static INPUT: Inbox<Callback> = Inbox::new();
pub(super) static OUTPUT: Inbox<Callback> = Inbox::new();

pub(super) enum Callback {
    Found(Identity, bool),
    Connected(u16, Identity),
    Prompt(Method),
    Authenticated,
    Map(Vec<u8>),
    Report(u16, [u8; 16], usize, bool),
    Subscription(u16, [u8; 2]),
    Blocked(bool),
}

const MEDIA_BLE_EVENT_FOUND: u32 = 1;
const MEDIA_BLE_EVENT_CONNECTED: u32 = 2;
const MEDIA_BLE_EVENT_COMPARE: u32 = 3;
const MEDIA_BLE_EVENT_DISPLAY: u32 = 4;
const MEDIA_BLE_EVENT_AUTH: u32 = 5;
const MEDIA_BLE_EVENT_MAP: u32 = 6;
const MEDIA_BLE_EVENT_REPORT: u32 = 7;
const MEDIA_BLE_EVENT_WRITE: u32 = 8;
const MEDIA_BLE_EVENT_BLOCKED: u32 = 9;
const MEDIA_BLE_EVENT_LOST: u32 = 10;

unsafe extern "C" {
    pub(super) safe fn media_wireless_start() -> bool;
    pub(super) fn media_ble_start(map: *const u8, length: u16) -> bool;
    pub(super) safe fn media_ble_scan(token: u16) -> bool;
    pub(super) fn media_ble_open(token: u16, address: *const u8, kind: u8, pairing: bool) -> bool;
    pub(super) fn media_ble_advertise(token: u16, expected: *const u8, kind: u8) -> bool;
    pub(super) safe fn media_ble_stop(output: bool);
    pub(super) safe fn media_ble_confirm(output: bool, token: u16) -> bool;
    pub(super) fn media_ble_bond(
        address: *const u8,
        kind: u8,
        remove: bool,
        identity: *mut u8,
    ) -> bool;
    pub(super) safe fn media_ble_notify(
        token: u16,
        connection: u16,
        attribute: u16,
        value: u8,
    ) -> bool;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_ble_event(
    output: bool,
    token: u16,
    event: u32,
    value: u32,
    data: *const u8,
    length: usize,
) {
    let inbox = if output { &OUTPUT } else { &INPUT };
    let Some(id) = LinkId::new(token) else { return };
    if !inbox.current(id) {
        return;
    }
    let bytes = if length == 0 || data.is_null() || length > 512 {
        &[][..]
    } else {
        // SAFETY: Bluedroid lends exactly length bytes until callback return.
        unsafe { std::slice::from_raw_parts(data, length) }
    };
    let identity = || Identity {
        kind: value as u8,
        address: bytes.try_into().unwrap(),
    };
    let item = match event {
        MEDIA_BLE_EVENT_FOUND if bytes.len() == 6 => Callback::Found(identity(), value >> 8 != 0),
        MEDIA_BLE_EVENT_CONNECTED if bytes.len() == 6 => {
            Callback::Connected((value >> 8) as u16, identity())
        }
        MEDIA_BLE_EVENT_COMPARE => Callback::Prompt(Method::Compare(Secret::new(value))),
        MEDIA_BLE_EVENT_DISPLAY => Callback::Prompt(Method::Display(Secret::new(value))),
        MEDIA_BLE_EVENT_AUTH => Callback::Authenticated,
        MEDIA_BLE_EVENT_MAP if !bytes.is_empty() => Callback::Map(bytes.to_vec()),
        MEDIA_BLE_EVENT_REPORT if (1..=16).contains(&bytes.len()) => {
            let mut report = [0; 16];
            report[..bytes.len()].copy_from_slice(bytes);
            Callback::Report(value as u16, report, bytes.len(), true)
        }
        MEDIA_BLE_EVENT_WRITE if bytes.len() == 2 => {
            Callback::Subscription(value as u16, [bytes[0], bytes[1]])
        }
        MEDIA_BLE_EVENT_BLOCKED => Callback::Blocked(value != 0),
        MEDIA_BLE_EVENT_LOST => {
            inbox.invalidate(id);
            WAKE.signal();
            return;
        }
        _ => {
            inbox.invalidate(id);
            WAKE.signal();
            return;
        }
    };
    inbox.push(id, item);
    WAKE.signal();
}

#[cfg(all(test, not(target_os = "espidf")))]
include!("callback_tests.rs");

pub(super) fn resolve(id: Identity) -> Option<Identity> {
    let mut identity = [0; 7];
    // SAFETY: the stack reads six bytes and returns a type plus six bytes.
    if !unsafe { media_ble_bond(id.address.as_ptr(), id.kind, false, identity.as_mut_ptr()) } {
        return None;
    }
    Some(Identity {
        kind: identity[0],
        address: identity[1..].try_into().unwrap(),
    })
}

pub(super) fn bonded(id: Identity) -> bool {
    // SAFETY: SDK copies/compares this six-byte address synchronously.
    unsafe { media_ble_bond(id.address.as_ptr(), id.kind, false, std::ptr::null_mut()) }
}
pub(super) fn remove(id: Identity) -> bool {
    // SAFETY: the SDK copies the address. Keep the tombstone until absent.
    unsafe { media_ble_bond(id.address.as_ptr(), id.kind, true, std::ptr::null_mut()) }
}

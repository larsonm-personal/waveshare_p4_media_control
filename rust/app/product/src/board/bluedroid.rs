//! Physical radio. SDK events carry facts, never application commands.
use super::*;
use crate::device::bluetooth::{
    InputLink,
    pairing::{Method, Request},
};
use hid_input::{Identity, media_keys::LinkId};
use sdk::Callback;
pub(super) mod player;
pub(super) mod radio;
mod sdk;

pub(super) fn start() -> bool {
    let map = hid_input::REPORT_MAP;
    // SAFETY: the report map has static storage for the service lifetime.
    sdk::media_wireless_start() && unsafe { sdk::media_ble_start(map.as_ptr(), map.len() as u16) }
}

pub(super) fn invalidate() {
    sdk::INPUT.update(|event| {
        if let Callback::Report(_, _, _, fresh) = event {
            *fresh = false
        }
    });
}

pub(super) fn suspend(link: &mut InputLink) {
    radio::issue(Request::Stop);
    link.stop();
}
pub(super) fn release() {
    // The room releases any routed player key before opening the dialog.
}
pub(super) fn poll(room: &mut Room, idle: bool) {
    if radio::background(room, idle).is_err() {
        suspend(&mut room.hid);
        room.release_player();
    }
}

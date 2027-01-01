//! Test cable in the dedicated ESP-EMU build only. Synthetic callbacks
//! cannot supply a dial action or approve a private pairing prompt.
pub(super) mod player;
pub(super) mod radio;
#[cfg(any(feature = "board", feature = "network-trial", feature = "update-trial"))]
compile_error!("The HID trial requires a separate emulator image.");

use super::*;
use crate::device::bluetooth::{Edge, InputLink};
use hid_input::{Identity, host::Peer, media_keys::LinkId, sample};
use puck_profiles::devices::input::Kind;

const MAP: u8 = 2;

enum Callback {
    Pairing(u32, crate::device::bluetooth::pairing::Event<'static>),
    Attach(Peer, Kind),
    Report(Peer, u8, u16, Vec<u8>),
    Disconnect(LinkId),
    Overflow,
}

// Never wait for NVS, the display or a worker on the cable task. If the
// slot overflows retire the link rather than risk losing a release.
static NEXT: Mutex<Option<Callback>> = Mutex::new(None);

pub(super) fn accept(packet: &[u8]) -> bool {
    if player::accept(packet) {
        return true;
    }
    let [0, b'B', opcode, token, rest @ ..] = packet else {
        return false;
    };
    let Some(token) = LinkId::new(u16::from(*token)) else {
        return true;
    };
    let peer = |id| Peer {
        identity: Identity {
            kind: 1,
            address: [id; 6],
        },
        token,
        bonded: true,
        encrypted: true,
        central: true,
    };
    let event = match (*opcode, rest) {
        (2, [id, role]) => {
            let Some(kind) = radio::kind(*role) else {
                return true;
            };
            Callback::Attach(peer(*id), kind)
        }
        (3, [id, map, lo, hi, data @ ..]) if matches!(data.len(), 1 | 8) => Callback::Report(
            peer(*id),
            *map,
            u16::from_le_bytes([*lo, *hi]),
            data.to_vec(),
        ),
        (4, []) => {
            radio::lost(token);
            Callback::Disconnect(token)
        }
        (10, [id]) => {
            radio::refuse_once(peer(*id).identity);
            return true;
        }
        (6..=9, bytes) => {
            let Some(callback) = radio::decode(*opcode, token, bytes) else {
                return true;
            };
            callback
        }
        _ => return true,
    };
    let mut next = NEXT.lock().unwrap();
    *next = Some(if next.is_some() {
        Callback::Overflow
    } else {
        event
    });
    drop(next);
    WAKE.signal();
    true
}

pub(super) fn invalidate() {
    let mut next = NEXT.lock().unwrap();
    if matches!(*next, Some(Callback::Report(..))) {
        *next = Some(Callback::Overflow);
    }
}

pub(super) fn suspend(link: &mut InputLink) {
    NEXT.lock().unwrap().take();
    if link.stop() == Some(Edge::Release) {
        release();
    }
}

// This is the output boundary until player routing is connected.
pub(super) fn release() {
    println!("HID trial release");
}

pub(super) fn poll(room: &mut Room, idle: bool) {
    let event = NEXT.lock().unwrap().take();
    let Some(event) = event else {
        return;
    };
    let status = match event {
        Callback::Pairing(..) => return,
        Callback::Attach(peer, kind) => {
            let descriptor = match kind {
                Kind::Keyboard => sample::KEYBOARD,
                Kind::Clicker => sample::CLICKER,
            };
            if room
                .hid
                .attach(&room.settings.saved, &Nvs, peer, MAP, descriptor)
                .unwrap_or(false)
            {
                "attached"
            } else {
                "rejected"
            }
        }
        Callback::Disconnect(token) => {
            if room.hid.disconnect(token) == Some(Edge::Release) {
                release();
            }
            "disconnected"
        }
        Callback::Overflow => {
            if room.hid.stop() == Some(Edge::Release) {
                release();
            }
            "reset"
        }
        Callback::Report(peer, map, reference, bytes) => {
            let enabled = idle
                && !room.frame.dark
                && !matches!(room.frame.page, "pairing" | "network")
                && room.pairings.review.window().is_none()
                && room.pending.input.is_none()
                && !room.pending.reload
                && !room.pending.network_changed
                && !room.dial.local_contact();
            match room
                .hid
                .report(peer, map, reference, &bytes, now(), enabled)
            {
                Some(Edge::Dial(action)) => {
                    room.pending.input = Some(action);
                    "edge"
                }
                Some(Edge::Media(action)) => match action {
                    hid_input::media_keys::NEXT => "next",
                    hid_input::media_keys::PREVIOUS => "previous",
                    _ => "play",
                },
                Some(Edge::Release) => "release",
                None => "idle",
            }
        }
    };
    println!("HID trial {status}");
}

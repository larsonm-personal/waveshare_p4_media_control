use super::*;
use crate::device::bluetooth::Edge;
pub(in crate::board) fn deliver(
    room: &mut Room,
    idle: bool,
    peer: hid_input::host::Peer,
    map: u8,
    reference: u16,
    bytes: &[u8],
    fresh: bool,
) -> &'static str {
    let enabled = fresh
        && idle
        && !room.frame.dark
        && !matches!(room.frame.page, "pairing" | "network")
        && room.pairings.review.window().is_none()
        && room.pending.input.is_none()
        && !room.pending.reload
        && !room.pending.network_changed
        && !room.dial.local_contact();
    match room.hid.report(peer, map, reference, bytes, now(), enabled) {
        Some(Edge::Dial(action)) => {
            room.pending.input = Some(action);
            "edge"
        }
        Some(Edge::Media(action)) => {
            room.pending.input =
                crate::device::bluetooth::keys::media(action).map(Action::Playback);
            match action {
                hid_input::media_keys::NEXT => "next",
                hid_input::media_keys::PREVIOUS => "previous",
                _ => "play",
            }
        }
        Some(Edge::Release) => {
            room.release_player();
            "release"
        }
        None => "idle",
    }
}

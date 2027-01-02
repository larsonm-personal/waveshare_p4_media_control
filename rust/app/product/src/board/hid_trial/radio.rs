//! The simulated controller delivers callbacks only for the issued scan.
//! No request, passkey or approval is printed on the test cable.
use super::*;
use crate::device::bluetooth::pairing::{Event, Method, Request};
use puck_profiles::Secret;

static LINK: Mutex<Option<Peer>> = Mutex::new(None);
static REFUSED: Mutex<Option<Identity>> = Mutex::new(None);

pub(super) fn refuse_once(id: Identity) {
    *REFUSED.lock().unwrap() = Some(id);
}

pub(in crate::board) fn remove(id: Identity) -> bool {
    // The stack may already have removed it before a reboot. Missing
    // bonds count as success, so retrying the same request is safe.
    let mut refusal = REFUSED.lock().unwrap();
    if *refusal == Some(id) {
        *refusal = None;
        return false;
    }
    true
}

pub(super) fn lost(token: LinkId) {
    let mut current = LINK.lock().unwrap();
    if current.is_some_and(|p| p.token == token) {
        *current = None;
    }
}

pub(in crate::board) fn peer() -> Option<Peer> {
    *LINK.lock().unwrap()
}

static CURRENT: Mutex<Request> = Mutex::new(Request::Stop);

pub(in crate::board) fn issue(request: Request) {
    *CURRENT.lock().unwrap() = request;
    *LINK.lock().unwrap() = None;
}

pub(super) fn kind(value: u8) -> Option<Kind> {
    match value {
        1 => Some(Kind::Keyboard),
        2 => Some(Kind::Clicker),
        _ => None,
    }
}

// A fixture supplies the scan generation, a synthetic identity and the
// negotiated facts. Unlike ordinary reports these cannot enter the dial.
pub(super) fn decode(op: u8, token: LinkId, data: &[u8]) -> Option<Callback> {
    let [a, b, c, d, device, payload @ ..] = data else {
        return None;
    };
    let scan = u32::from_le_bytes([*a, *b, *c, *d]);
    let identity = Identity {
        kind: 1,
        address: [*device; 6],
    };
    let request = *CURRENT.lock().unwrap();
    let event = match (request, op, payload) {
        (Request::Scan(epoch, filter), 6, [role, strength, name @ ..]) if scan == epoch => {
            let kind = kind(*role)?;
            if !matches!(
                (filter, kind),
                (Kind::Keyboard, Kind::Keyboard) | (Kind::Clicker, Kind::Clicker)
            ) {
                return None;
            }
            Event::Found {
                identity,
                kind,
                nearby: *strength != 0,
                name: std::str::from_utf8(&name[..name.len().min(24)])
                    .ok()?
                    .to_owned(),
            }
        }
        (Request::Connect(epoch, _) | Request::Approve(epoch, ..), 7, [style, x, y, z])
            if scan == epoch =>
        {
            let code = Secret::new(u32::from_le_bytes([*x, *y, *z, 0]));
            let method = match style {
                0 => Method::NoCode,
                1 => Method::Display(code),
                2 => Method::Compare(code),
                _ => return None,
            };
            Event::Prompt {
                identity,
                token,
                method,
            }
        }
        (Request::Approve(epoch, selected, link), 8, [role, flags]) if scan == epoch => {
            if identity != selected || link != token {
                return Some(Callback::Pairing(scan, Event::Rejected(selected)));
            }
            let peer = Peer {
                identity,
                token,
                encrypted: flags & 1 != 0,
                bonded: flags & 2 != 0,
                central: flags & 4 != 0,
            };
            let descriptor = match kind(*role)? {
                Kind::Keyboard => sample::KEYBOARD,
                Kind::Clicker => sample::CLICKER,
            };
            *LINK.lock().unwrap() = Some(peer);
            Event::Secured {
                peer,
                map: MAP,
                descriptor: descriptor.to_vec(),
            }
        }
        (Request::Connect(epoch, selected) | Request::Approve(epoch, selected, _), 9, [])
            if scan == epoch && identity == selected =>
        {
            Event::Rejected(identity)
        }
        _ => return None,
    };
    Some(Callback::Pairing(scan, event))
}

pub(in crate::board) fn next() -> std::result::Result<Option<(u32, Event)>, ()> {
    let callback = NEXT.lock().unwrap().take();
    match callback {
        Some(Callback::Pairing(scan, event)) => Ok(Some((scan, event))),
        Some(Callback::Disconnect(id)) => match *CURRENT.lock().unwrap() {
            Request::Connect(scan, _) | Request::Approve(scan, _, _) => {
                Ok(Some((scan, Event::Lost(id))))
            }
            _ => Ok(None),
        },
        Some(Callback::Overflow) => Err(()),
        Some(Callback::Report(peer, map, id, bytes, _)) => match *CURRENT.lock().unwrap() {
            Request::Approve(scan, _, token) if token == peer.token => Ok(Some((
                scan,
                Event::Report {
                    peer,
                    map,
                    id,
                    bytes,
                },
            ))),
            _ => Ok(None),
        },
        // A normal attachment cannot authorize a pairing.
        _ => Ok(None),
    }
}

//! The HID host may learn the report map before or after authentication.
//! Never attach, test or deliver until both have arrived for this attempt.
use super::*;
use crate::device::bluetooth::pairing::Event;
use hid_input::host::Peer;
use puck_profiles::devices::input::Kind;
use sdk::INPUT;

struct Attempt {
    token: LinkId,
    scan: u32,
    filter: Option<Kind>,
    selected: Option<Identity>,
    prompt: bool,
    approved: bool,
    authenticated: bool,
    descriptor: Option<Vec<u8>>,
    attached: bool,
}

static ATTEMPT: Mutex<Option<Attempt>> = Mutex::new(None);
type Check<T> = std::result::Result<T, ()>;

impl Attempt {
    fn peer(&self) -> Option<Peer> {
        if !self.attached || !INPUT.current(self.token) {
            return None;
        }
        Some(Peer {
            identity: self.selected?,
            token: self.token,
            central: true,
            bonded: true,
            encrypted: true,
        })
    }
    fn event(&mut self) -> Check<Option<Event>> {
        let token = self.token;
        if !INPUT.current(token) {
            return Err(());
        }
        if self.approved
            && self.authenticated
            && !self.attached
            && let Some(descriptor) = self.descriptor.take()
        {
            let original = self.selected.ok_or(())?;
            let stable = sdk::resolve(original).ok_or(())?;
            if original != stable {
                if self.scan == 0 {
                    return Err(());
                }
                self.selected = Some(stable);
                self.descriptor = Some(descriptor);
                return Ok(Some(Event::Resolved(token, original, stable)));
            }
            self.attached = true;
            return Ok(Some(Event::Secured {
                peer: self.peer().ok_or(())?,
                map: 0,
                descriptor,
            }));
        }
        let Some(callback) = INPUT.pop(token)? else {
            return Ok(None);
        };
        let event = match callback {
            Callback::Found(identity, nearby) if self.selected.is_none() => {
                let kind = self.filter.ok_or(())?;
                Event::Found {
                    identity,
                    kind,
                    name: "HID".into(),
                    nearby,
                }
            }
            Callback::Prompt(method) if !self.prompt && !self.approved => {
                self.prompt = true;
                Event::Prompt {
                    identity: self.selected.ok_or(())?,
                    token,
                    method,
                }
            }
            Callback::Authenticated => {
                self.authenticated = true;
                if self.approved || self.prompt {
                    return Ok(None);
                }
                self.prompt = true;
                Event::Prompt {
                    identity: self.selected.ok_or(())?,
                    token,
                    method: Method::NoCode,
                }
            }
            Callback::Map(map) if !self.attached => {
                self.descriptor = Some(map);
                return Ok(None);
            }
            Callback::Report(id, data, len, fresh) if self.attached && fresh => Event::Report {
                peer: self.peer().ok_or(())?,
                map: 0,
                id,
                bytes: data[..len].to_vec(),
            },
            Callback::Report(..) => return Ok(None),
            _ => return Err(()),
        };
        Ok(Some(event))
    }
}

pub(in crate::board) fn remove(id: Identity) -> bool {
    sdk::remove(id)
}
pub(in crate::board) fn peer() -> Option<Peer> {
    ATTEMPT.lock().unwrap().as_ref()?.peer()
}
pub(in crate::board) fn issue(request: Request) {
    let mut current = ATTEMPT.lock().unwrap();
    match request {
        Request::Approve(scan, id, token) => {
            if let Some(a) = current.as_mut()
                && a.scan == scan
                && a.selected == Some(id)
                && a.token == token
                && a.prompt
                && INPUT.current(token)
                && sdk::media_ble_confirm(false, token.get())
            {
                a.approved = true;
            } else {
                INPUT.end()
            }
        }
        _ => {
            if current.take().is_some() {
                INPUT.end();
                sdk::media_ble_stop(false);
            }
            match request {
                Request::Scan(scan, kind) => *current = begin(scan, Some(kind), None),
                Request::Connect(scan, id) => *current = begin(scan, None, Some(id)),
                _ => {}
            }
        }
    }
}

fn begin(scan: u32, filter: Option<Kind>, selected: Option<Identity>) -> Option<Attempt> {
    let token = INPUT.begin()?;
    let ok = if let Some(id) = selected {
        // SAFETY: open copies the address into its own single worker slot.
        unsafe { sdk::media_ble_open(token.get(), id.address.as_ptr(), id.kind, scan != 0) }
    } else {
        sdk::media_ble_scan(token.get())
    };
    if !ok {
        INPUT.invalidate(token)
    }
    Some(Attempt {
        token,
        scan,
        filter,
        selected,
        prompt: false,
        approved: scan == 0,
        authenticated: false,
        descriptor: None,
        attached: false,
    })
}

pub(in crate::board) fn restore(id: Identity) {
    let mut current = ATTEMPT.lock().unwrap();
    if current.is_none() && sdk::bonded(id) {
        *current = begin(0, None, Some(id))
    }
}

pub(in crate::board) fn next() -> Check<Option<(u32, Event)>> {
    let mut current = ATTEMPT.lock().unwrap();
    let Some(a) = current.as_mut() else {
        return Ok(None);
    };
    Ok(a.event()?.map(|e| (a.scan, e)))
}

#[cfg(target_os = "espidf")]
pub(super) fn background(room: &mut Room, idle: bool) -> Check<()> {
    let mut current = ATTEMPT.lock().unwrap();
    let Some(a) = current.as_mut() else {
        return Ok(());
    };
    if a.scan != 0 {
        return Err(());
    }
    if a.attached {
        let peer = a.peer().ok_or(())?;
        match INPUT.pop(a.token)? {
            Some(Callback::Report(id, bytes, len, fresh)) => {
                bluetooth::report::deliver(room, idle, peer, 0, id, &bytes[..len], fresh);
            }
            None => {}
            _ => return Err(()),
        }
    } else if let Some(event) = a.event()? {
        let Event::Secured {
            peer,
            map,
            descriptor,
        } = event
        else {
            return Err(());
        };
        if !room
            .hid
            .attach(&room.settings.saved, &Nvs, peer, map, &descriptor)
            .unwrap_or(false)
        {
            return Err(());
        }
    }
    Ok(())
}

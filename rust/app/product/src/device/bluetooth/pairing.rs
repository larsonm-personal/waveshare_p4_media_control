//! Private input pairing. The dial alone drives transitions that start
//! discovery, choose an identity or authorize the negotiated method.
use hid_input::{
    Identity,
    host::{Event as Key, Peer},
    media_keys::{LinkId, NEXT, PLAY_PAUSE, PREVIOUS},
};
use puck_profiles::{
    Secret, Store,
    devices::{
        Devices,
        input::{Binding, Input, Kind, Prompt},
    },
};

#[cfg(all(test, feature = "hid-trial"))]
mod tests;

pub enum Method {
    Display(Secret<u32>),
    Compare(Secret<u32>),
    NoCode,
}

impl Method {
    /// Only the private panel needs a formatted code. Preserve leading zeroes.
    pub fn digits(&self) -> Option<Secret<String>> {
        match self {
            Self::Display(code) | Self::Compare(code) if **code <= 999_999 => {
                Some(Secret::new(format!("{:06}", **code)))
            }
            _ => None,
        }
    }
}

pub enum Event {
    Found {
        identity: Identity,
        kind: Kind,
        name: String,
        nearby: bool,
    },
    Prompt {
        identity: Identity,
        token: LinkId,
        method: Method,
    },
    Secured {
        peer: Peer,
        map: u8,
        descriptor: Vec<u8>,
    },
    Report {
        peer: Peer,
        map: u8,
        id: u16,
        bytes: Vec<u8>,
    },
    // Only the physical host can report a stack-resolved alias. Keep the
    // original address and token until the local confirmation has happened.
    #[cfg(any(test, feature = "board-ble"))]
    Resolved(LinkId, Identity, Identity),
    Rejected(Identity),
    Lost(LinkId),
}

/// Each new request supersedes the last one. Stop cancels scanning and
/// retires any provisional connection, including an uncommitted test.
#[derive(Clone, Copy)]
pub enum Request {
    Scan(u32, Kind),
    Connect(u32, Identity),
    Approve(u32, Identity, LinkId),
    Stop,
}

pub struct Candidate {
    identity: Identity,
    pub label: String,
}

pub struct Target {
    pub kind: Kind,
    pub device: Candidate,
}

/// Retain the local prompt and descriptor-checked host only for the
/// subsequent key test. Pairing by itself never changes a saved binding.
pub struct Review {
    input: Input,
    prompt: Prompt,
    peer: Peer,
    pub kind: Kind,
    pub tested: Option<Binding>,
}

#[derive(Default)]
pub enum Page {
    #[default]
    Closed,
    Choose,
    Manage(Binding),
    Edit {
        button: u16,
        action: u16,
    },
    Forget,
    RetryRemoval,
    Message(&'static str),
    Scan(Kind, Vec<Candidate>),
    Connecting(Target),
    Confirm(Target, LinkId, Method),
    Waiting(Target, LinkId, Method),
    Ready(Box<Review>),
    Failed(&'static str),
}

#[derive(Default)]
pub struct Pairing {
    scan: u32,
    replacing: bool,
    page: Page,
    until: u64,
}

fn next_action(action: u16) -> u16 {
    match action {
        PLAY_PAUSE => NEXT,
        NEXT => PREVIOUS,
        _ => PLAY_PAUSE,
    }
}

impl Pairing {
    pub fn manage(&mut self, binding: Option<Binding>, now: u64) {
        self.replacing = binding.is_some();
        self.show(binding.map_or(Page::Choose, Page::Manage), now, 90);
    }

    pub fn replacing(&self) -> bool {
        self.replacing
    }

    pub fn message(&mut self, text: &'static str, now: u64) {
        self.show(Page::Message(text), now, 30);
    }

    pub fn removal_pending(&mut self, now: u64) {
        self.show(Page::RetryRemoval, now, 60);
    }

    /// The local button caption must agree with the current private slot.
    /// Re-read security from the link owner at approval, never from the UI.
    pub fn save(
        &mut self,
        devices: &mut Devices,
        store: &impl Store,
        current: Peer,
        now: u64,
    ) -> Result<(), String> {
        let Page::Ready(mut review) = std::mem::take(&mut self.page) else {
            return Err("No input test.".into());
        };
        if devices.input_binding(store)?.is_some() != self.replacing {
            return Err("Selection changed.".into());
        }
        let action = match review.tested {
            Some(Binding::Clicker { action, .. }) => Some(action),
            Some(Binding::Keyboard) => None,
            None => return Err("Test the input first.".into()),
        };
        review
            .input
            .confirm(review.prompt, devices, store, current, action, now)
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn seconds(&self, now: u64) -> u64 {
        self.until.saturating_sub(now).div_ceil(1000)
    }

    fn show(&mut self, page: Page, now: u64, seconds: u64) {
        self.page = page;
        self.until = now.saturating_add(seconds * 1000);
    }

    pub fn open(&mut self, now: u64) {
        self.show(Page::Choose, now, 90);
    }

    pub fn fail(&mut self, reason: &'static str, now: u64) {
        self.show(Page::Failed(reason), now, 30);
    }

    pub fn expire(&mut self, now: u64) -> bool {
        if now < self.until || matches!(self.page, Page::Closed) {
            return false;
        }
        match self.page {
            Page::Choose
            | Page::Failed(_)
            | Page::Message(_)
            | Page::Manage(_)
            | Page::Edit { .. }
            | Page::Forget
            | Page::RetryRemoval => self.page = Page::Closed,
            Page::Scan(..) => self.fail("Search timed out", now),
            _ => self.fail("Pairing timed out", now),
        }
        true
    }

    /// The caller takes one click from the current private card before
    /// processing further callbacks. A redraw retires its click handlers.
    pub fn tap(&mut self, button: usize, now: u64) -> Option<Request> {
        if self.expire(now) || button == 0 {
            if button == 0 {
                self.page = Page::Closed;
            }
            return Some(Request::Stop);
        }
        match (std::mem::take(&mut self.page), button) {
            (Page::Manage(_), 1) => {
                self.open(now);
                Some(Request::Stop)
            }
            (Page::Manage(_), 2) => {
                self.show(Page::Forget, now, 30);
                Some(Request::Stop)
            }
            (Page::Manage(Binding::Clicker { button, action }), 3) => {
                self.show(Page::Edit { button, action }, now, 60);
                Some(Request::Stop)
            }
            (Page::Edit { button, action }, 2) => {
                self.page = Page::Edit {
                    button,
                    action: next_action(action),
                };
                Some(Request::Stop)
            }
            (Page::Choose, 1 | 2) => {
                self.scan = self.scan.wrapping_add(1);
                let kind = if button == 1 {
                    Kind::Keyboard
                } else {
                    Kind::Clicker
                };
                self.show(Page::Scan(kind, Vec::new()), now, 30);
                Some(Request::Scan(self.scan, kind))
            }
            (Page::Scan(kind, mut rows), 1..=3) if button <= rows.len() => {
                let device = rows.remove(button - 1);
                let request = Request::Connect(self.scan, device.identity);
                self.show(Page::Connecting(Target { kind, device }), now, 20);
                Some(request)
            }
            (Page::Confirm(target, token, method), 1) => {
                let request = Request::Approve(self.scan, target.device.identity, token);
                // Confirmation never extends the negotiated deadline.
                self.page = Page::Waiting(target, token, method);
                Some(request)
            }
            (Page::Failed(_), 1) => {
                self.open(now);
                Some(Request::Stop)
            }
            (page, _) => {
                self.page = page;
                None
            }
        }
    }

    pub fn cycle_action(&mut self) -> bool {
        if let Page::Ready(review) = &mut self.page
            && let Some(Binding::Clicker { action, .. }) = &mut review.tested
        {
            *action = next_action(*action);
            return true;
        }
        false
    }

    /// Ignore late scans. A callback for the active attempt must match
    /// both the selected identity and the connection that showed the code.
    pub fn receive(&mut self, scan: u32, event: Event, now: u64) -> bool {
        if self.expire(now) {
            return true;
        }
        if scan != self.scan {
            return false;
        }
        match (&mut self.page, event) {
            #[cfg(any(test, feature = "board-ble"))]
            (Page::Waiting(target, token, _), Event::Resolved(link, original, stable))
                if *token == link && target.device.identity == original =>
            {
                target.device.identity = stable;
                return false;
            }
            (
                Page::Scan(filter, rows),
                Event::Found {
                    identity,
                    kind,
                    name,
                    nearby,
                },
            ) => {
                if !matches!(
                    (*filter, kind),
                    (Kind::Keyboard, Kind::Keyboard) | (Kind::Clicker, Kind::Clicker)
                ) || rows.len() >= 3
                    || rows.iter().any(|r| r.identity == identity)
                {
                    return false;
                }
                // Append in discovery order. Never move a row under a finger.
                let short: String = name
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                    .take(10)
                    .collect();
                let name = if short.trim().is_empty() {
                    "Input"
                } else {
                    short.trim()
                };
                let hint = if nearby { "near" } else { "weak" };
                let letter = char::from(b'A' + rows.len() as u8);
                rows.push(Candidate {
                    identity,
                    label: format!("{letter}  {name}  ({hint})"),
                });
            }
            (
                Page::Connecting(target),
                Event::Prompt {
                    identity,
                    token,
                    method,
                },
            ) => {
                let valid = match &method {
                    Method::Display(n) => matches!(target.kind, Kind::Keyboard) && **n <= 999_999,
                    Method::Compare(n) => **n <= 999_999,
                    Method::NoCode => true,
                };
                if identity != target.device.identity || !valid {
                    self.fail("Check the selected device", now);
                } else if let Page::Connecting(target) = std::mem::take(&mut self.page) {
                    self.show(Page::Confirm(target, token, method), now, 60);
                }
            }
            (
                Page::Waiting(target, token, _),
                Event::Secured {
                    peer,
                    map,
                    descriptor,
                },
            ) => {
                let mut input = Input::default();
                if *token == peer.token
                    && let Some(prompt) = input.begin(
                        target.device.identity,
                        target.kind,
                        peer,
                        map,
                        &descriptor,
                        now,
                    )
                {
                    let kind = target.kind;
                    self.show(
                        Page::Ready(Box::new(Review {
                            input,
                            prompt,
                            peer,
                            kind,
                            tested: None,
                        })),
                        now,
                        60,
                    );
                } else {
                    self.fail("Could not verify input", now);
                }
            }
            (
                Page::Ready(review),
                Event::Report {
                    peer,
                    map,
                    id,
                    bytes,
                },
            ) => {
                if peer.token != review.peer.token {
                    return false;
                }
                if !peer.trusted(review.peer.identity) {
                    self.fail("Could not verify input", now);
                    return true;
                }
                if review.tested.is_some() {
                    return false;
                }
                let key = review.input.report(peer, map, id, &bytes, now);
                if let Some(Key::Learned(button)) = key {
                    review.tested = Some(Binding::Clicker {
                        button,
                        action: PLAY_PAUSE,
                    });
                } else if review.input.keyboard_tested() {
                    review.tested = Some(Binding::Keyboard);
                }
                return review.tested.is_some();
            }
            // A replacement challenge must never inherit an earlier tap.
            (Page::Confirm(..) | Page::Waiting(..) | Page::Ready(_), Event::Prompt { .. }) => {
                self.fail("Pairing request changed", now);
            }
            (Page::Ready(review), Event::Secured { peer, .. })
                if peer.token == review.peer.token && !peer.trusted(review.peer.identity) =>
            {
                self.fail("Could not verify input", now);
            }
            (Page::Ready(review), Event::Rejected(id)) if id == review.peer.identity => {
                self.fail("Pairing declined", now);
            }
            (Page::Connecting(_), Event::Lost(_)) => self.fail("Connection lost", now),
            (Page::Confirm(..) | Page::Connecting(_), Event::Secured { .. }) => {
                self.fail("Unexpected connection", now);
            }
            (
                Page::Connecting(t) | Page::Confirm(t, ..) | Page::Waiting(t, ..),
                Event::Rejected(id),
            ) if id == t.device.identity => self.fail("Pairing declined", now),
            (Page::Confirm(_, token, _) | Page::Waiting(_, token, _), Event::Lost(id))
                if id == *token =>
            {
                self.fail("Connection lost", now)
            }
            (Page::Ready(review), Event::Lost(id)) if id == review.peer.token => {
                self.fail("Connection lost", now)
            }
            _ => return false,
        }
        true
    }
}

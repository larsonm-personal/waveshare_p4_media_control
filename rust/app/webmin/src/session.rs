//! One session table per listener. Replacing that listener on a lease
//! change retires all cookies and their conditional read tags.
use crate::BrowserId;
use crate::{
    Answer, Command, Incoming, LoginLimit, Problem, Work,
    access::same,
    etag::DialTags,
    route::{Request, Signed},
};
use zeroize::Zeroizing;

const SESSION_MS: u64 = 15 * 60 * 1000;
const CAPACITY: usize = 6;

pub trait Authority {
    /// Compare against the protected credential on the owning task.
    fn verify(&self, password: &str) -> bool;
    /// Supply an independent owner ID, cookie and dial tag prefix.
    fn issue(&mut self) -> Ticket;
    /// Release controls, equipment setup and recording for the old owner.
    fn revoke(&mut self, owner: BrowserId);
}

pub struct Ticket {
    cookie: Zeroizing<String>,
    owner: BrowserId,
    tags: DialTags,
}

impl Ticket {
    pub fn new(cookie: String, owner: BrowserId, prefix: [u32; 2]) -> Self {
        Self {
            cookie: Zeroizing::new(cookie),
            owner,
            tags: DialTags::new(prefix[0], prefix[1]),
        }
    }
    pub fn owner(&self) -> BrowserId {
        self.owner
    }
    pub fn tag(&self, serial: u64) -> String {
        self.tags.encode(serial)
    }
}

struct Session {
    ticket: Ticket,
    expires: u64,
}

#[derive(Default)]
pub struct Sessions {
    limit: LoginLimit,
    active: Vec<Session>,
}

/// Borrow the ticket only while delivering this response. A caller cannot
/// accidentally reuse an index after logout, replacement or expiry.
pub enum Decision<'a> {
    Ready,
    SignedIn(&'a str),
    SignedOut,
    Image(&'a Ticket),
    Dispatch(&'a Ticket, Work),
}

impl Sessions {
    fn verify(
        &mut self,
        auth: &impl Authority,
        password: Option<Zeroizing<String>>,
        now: u64,
    ) -> Answer<()> {
        let wait = self.limit.retry_after(now);
        if wait != 0 {
            return Err(Problem::new(
                format!("Please wait {wait} s before trying again."),
                429,
            ));
        }
        let ok = password.is_some_and(|p| auth.verify(&p));
        self.limit.record(now, ok);
        if !ok {
            return Err(Problem::new(
                "Sign-in failed. Check your password and try again.",
                401,
            ));
        }
        Ok(())
    }

    fn remove(&mut self, index: usize, auth: &mut impl Authority) {
        let old = self.active.remove(index);
        auth.revoke(old.ticket.owner());
    }

    pub fn authorize(
        &mut self,
        incoming: Incoming<'_>,
        cookie: &str,
        now: u64,
        auth: &mut impl Authority,
    ) -> Answer<Decision<'_>> {
        for i in (0..self.active.len()).rev() {
            if self.active[i].expires <= now {
                self.remove(i, auth);
            }
        }
        let existing = self
            .active
            .iter()
            .position(|s| same(&s.ticket.cookie, cookie));
        let expires = now.saturating_add(SESSION_MS);
        let request = match incoming.0 {
            Request::Ready => return Ok(Decision::Ready),
            Request::Login(password) => {
                self.verify(auth, password, now)?;
                if let Some(i) = existing {
                    self.remove(i, auth);
                } else if self.active.len() == CAPACITY {
                    self.remove(0, auth);
                }
                self.active.push(Session {
                    ticket: auth.issue(),
                    expires,
                });
                return Ok(Decision::SignedIn(
                    &self.active.last().unwrap().ticket.cookie,
                ));
            }
            Request::Signed(request) => request,
        };
        let i = existing.ok_or_else(|| Problem::new("Sign in to Webmin.", 401))?;
        self.active[i].expires = expires;
        let work = match request {
            Signed::Image => return Ok(Decision::Image(&self.active[i].ticket)),
            Signed::Logout => {
                self.remove(i, auth);
                return Ok(Decision::SignedOut);
            }
            Signed::Pairing { allow, password } => {
                let allow = allow.ok_or("Expected a pairing choice.")?;
                if allow {
                    self.verify(auth, password, now)?;
                }
                Work::Room(Command::Pairing(allow))
            }
            Signed::Dial(tag) => Work::Room(Command::Dial(self.active[i].ticket.tags.decode(tag))),
            Signed::Dispatch(work) => work,
        };
        Ok(Decision::Dispatch(&self.active[i].ticket, work))
    }
}

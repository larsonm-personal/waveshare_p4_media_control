//! One local invitation and at most one phone proposal. Only a caller with
//! the displayed review code can take the candidate for a local save.
use super::Settings;
use crate::prelude::Result;

struct Proposal {
    request: String,
    candidate: Settings,
    code: u32,
}

pub struct Session {
    deadline: u64,
    pending: Option<Proposal>,
    closed: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum View<'a> {
    Closed,
    Waiting,
    Review {
        code: u32,
        ssid: &'a str,
        clock: Option<std::net::Ipv4Addr>,
    },
}

impl Session {
    pub fn open(now: u64) -> Self {
        Self {
            deadline: now.saturating_add(300_000),
            pending: None,
            closed: false,
        }
    }

    pub fn view(&self, now: u64) -> View<'_> {
        if self.closed || now >= self.deadline {
            View::Closed
        } else if let Some(p) = &self.pending {
            View::Review {
                code: p.code,
                ssid: &p.candidate.network,
                clock: p.candidate.time_server,
            }
        } else {
            View::Waiting
        }
    }

    /// A browser can recover an interrupted reply without reading another
    /// form's confirmation code. The local display still owns approval.
    pub fn status(&self, now: u64, request: &str) -> Result<Option<u32>> {
        match self.view(now) {
            View::Closed => Err("Setup ended.".into()),
            View::Waiting => Ok(None),
            View::Review { code, .. }
                if self.pending.as_ref().is_some_and(|p| p.request == request) =>
            {
                Ok(Some(code))
            }
            View::Review { .. } => Err(
                "Another form is waiting. Use the original tab or tap Cancel on the puck.".into(),
            ),
        }
    }

    pub fn offer(
        &mut self,
        now: u64,
        request: &str,
        candidate: Settings,
        random: u32,
    ) -> Result<u32> {
        if request.len() != 24 || !request.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Reopen the Wi-Fi form on your phone.".into());
        }
        if self.view(now) != View::Waiting {
            return Err("Setup closed or already in review.".into());
        }
        let code = random % 1_000_000;
        self.deadline = self.deadline.min(now.saturating_add(120_000));
        self.pending = Some(Proposal {
            request: request.into(),
            candidate,
            code,
        });
        Ok(code)
    }

    /// Expiry, refusal or a stale click destroys the proposal. A late HTTP
    /// callback cannot publish a new proposal after the display has closed.
    pub fn close(&mut self, now: u64, accepted: Option<u32>) -> Option<Settings> {
        if self.closed {
            return None;
        }
        self.closed = true;
        self.pending
            .take()
            .filter(|p| now < self.deadline && Some(p.code) == accepted)
            .map(|p| p.candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REQUEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaa";
    fn sample() -> Settings {
        Settings::phone(br#"{"ssid":"One","password":"sample 123"}"#).unwrap()
    }
    #[test]
    fn only_the_matching_form_recovers_its_code_before_expiry() {
        let mut session = Session::open(0);
        for invalid in [
            "",
            "short",
            "zzzzzzzzzzzzzzzzzzzzzzzz",
            "0123456789abcdef012345678",
        ] {
            assert!(session.offer(1, invalid, sample(), 7).is_err());
        }
        assert_eq!(session.status(2, "").unwrap(), None);
        session.offer(3, REQUEST, sample(), 7).unwrap();
        assert!(session.status(4, "").is_err());
        assert!(session.status(4, "bbbbbbbbbbbbbbbbbbbbbbbb").is_err());
        assert_eq!(session.status(120_002, REQUEST).unwrap(), Some(7));
        assert!(session.status(120_003, REQUEST).is_err());
        assert!(session.close(120_003, Some(7)).is_none());
    }
    #[test]
    fn a_late_proposal_cannot_extend_the_invitation() {
        let mut session = Session::open(1);
        assert_eq!(session.offer(299_999, REQUEST, sample(), 17).unwrap(), 17);
        assert_eq!(session.view(300_001), View::Closed);
        assert!(session.close(300_001, Some(17)).is_none());
        assert!(session.offer(300_001, REQUEST, sample(), 17).is_err());
    }
    #[test]
    fn only_the_visible_local_decision_can_take_the_one_proposal() {
        for (at, accepted, allowed) in [
            (9, Some(7), true),
            (9, None, false),
            (10, Some(8), false),
            (120_002, Some(7), false),
        ] {
            let mut session = Session::open(1);
            session.offer(2, REQUEST, sample(), 7).unwrap();
            assert!(session.offer(3, REQUEST, sample(), 8).is_err());
            assert_eq!(session.close(at, accepted).is_some(), allowed);
            assert!(session.close(at, Some(7)).is_none());
            assert_eq!(session.view(at), View::Closed);
        }
    }
}

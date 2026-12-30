//! Authorization and ownership of asynchronous setup requests. A browser
//! on the mirrored dial needs the same approval as the setup forms, but
//! only the forms fetch results by polling.
use super::{Endpoint, Job, Op};
use puck_policy::approval::{BrowserId, Origin, Review};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requester {
    Usb,
    Panel,
    Mirror(BrowserId),
    Web(BrowserId),
}

impl Requester {
    pub fn owns(self, id: BrowserId) -> bool {
        matches!(self, Self::Web(owner) | Self::Mirror(owner) if owner == id)
    }
    pub fn on_dial(self) -> bool {
        matches!(self, Self::Panel | Self::Mirror(_))
    }

    /// Reject jobs from the wrong surface before issuing a worker ticket.
    /// Only the two read-only equipment queries bypass the setup window.
    pub fn origin(self, purpose: Purpose, review: &Review) -> Option<Origin> {
        match (self, purpose) {
            (Self::Usb, Purpose::Usb) => Some(Origin::Local),
            (Self::Usb, _) | (_, Purpose::Usb) => None,
            (Self::Web(_), Purpose::Inputs | Purpose::Picture) => Some(Origin::Read),
            (Self::Web(owner), _) => review.window_for(owner).map(Origin::Browser),
            (Self::Panel, Purpose::Discover | Purpose::Pair(Endpoint::Denon | Endpoint::Tv)) => {
                Some(Origin::Local)
            }
            (
                Self::Mirror(owner),
                Purpose::Discover | Purpose::Pair(Endpoint::Denon | Endpoint::Tv),
            ) => review.window_for(owner).map(Origin::Browser),
            _ => None,
        }
    }
}

// The pending approval keeps only the operation kind. In particular it
// must never clone a pairing code or retain a setup token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Pair(Endpoint),
    StartShield,
    Inputs,
    Picture,
    Discover,
    Catalog,
    Account,
    Assign,
    Usb,
}
impl Purpose {
    pub fn for_job(job: &Job) -> Option<Self> {
        Some(match job.op {
            Op::PairDenon { .. } => Self::Pair(Endpoint::Denon),
            Op::PairTv(_) => Self::Pair(Endpoint::Tv),
            Op::PairShield { .. } => Self::Pair(Endpoint::Shield),
            Op::StartShield(_) => Self::StartShield,
            Op::Inputs => Self::Inputs,
            Op::Picture(_) => Self::Picture,
            Op::Discover(_) => Self::Discover,
            Op::Catalog(_) => Self::Catalog,
            Op::Enroll(ref request) => request.purpose(),
            Op::Poll | Op::Send | Op::Guard | Op::Route => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Requester::*;

    #[test]
    fn local_usb_browser_and_mirrored_dial_have_distinct_permissions() {
        let one = BrowserId::new([1; 16]);
        let two = BrowserId::new([2; 16]);
        let mut review = Review::default();
        let search = Purpose::Discover;
        let pair = Purpose::Pair(Endpoint::Tv);
        assert_eq!(Usb.origin(Purpose::Usb, &review), Some(Origin::Local));
        assert_eq!(Panel.origin(search, &review), Some(Origin::Local));
        assert_eq!(Panel.origin(pair, &review), Some(Origin::Local));
        assert_eq!(
            Web(one).origin(Purpose::Inputs, &review),
            Some(Origin::Read)
        );
        assert_eq!(
            Web(one).origin(Purpose::Picture, &review),
            Some(Origin::Read)
        );
        for source in [Web(one), Mirror(one), Usb] {
            assert_eq!(source.origin(pair, &review), None);
            assert_eq!(source.origin(search, &review), None);
        }
        let window = review.open(0, one).unwrap();
        for source in [Web(one), Mirror(one)] {
            assert_eq!(source.origin(pair, &review), Some(Origin::Browser(window)));
            assert_eq!(source.origin(Purpose::Usb, &review), None);
            assert!(source.owns(one) && !source.owns(two));
        }
        assert_eq!(
            Web(one).origin(Purpose::Assign, &review),
            Some(Origin::Browser(window))
        );
        for source in [Panel, Mirror(one), Usb, Web(two)] {
            assert_eq!(source.origin(Purpose::Assign, &review), None);
        }
        assert_eq!(
            Mirror(one).origin(Purpose::Pair(Endpoint::Shield), &review),
            None
        );
        assert!(review.close(window));
        assert_eq!(Mirror(one).origin(pair, &review), None);
        assert!(!Panel.owns(one) && !Usb.owns(one));
    }

    #[test]
    fn a_background_operation_can_never_match_a_setup_result() {
        for op in [Op::Poll, Op::Send, Op::Guard, Op::Route] {
            assert_eq!(Purpose::for_job(&Job::new(op)), None);
        }
    }
}

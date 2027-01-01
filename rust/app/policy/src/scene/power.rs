//! Power ordering and the observation barrier shared by execution and review.
//! A TV power change can also change the receiver. Re-read it before
//! deciding whether it still needs its own change.
use super::{Plan, Power, Readings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerPath {
    pub receiver: Power,
    pub change_receiver: bool,
    pub change_tv: bool,
    pub receiver_first: bool,
    pub linked_change: bool,
    pub guard: bool,
    pub since: u64,
}

impl Plan {
    pub fn power_path(self, s: &Readings<'_>) -> PowerPath {
        let coupled = self.linked && self.tv != Power::Unknown;
        let receiver = if coupled && !s.receiver.time.at_least(s.tv.time.stable) {
            Power::Unknown
        } else {
            s.receiver.value
        };
        let change_receiver = self.receiver != Power::Unknown && receiver != self.receiver;
        let change_tv = self.tv != Power::Unknown && s.tv.value != self.tv;
        let linked_change = change_tv && coupled;
        PowerPath {
            receiver,
            change_receiver,
            change_tv,
            receiver_first: change_receiver && (self.receiver == Power::Off || !linked_change),
            linked_change,
            guard: change_receiver || linked_change || self.receiver == Power::Off,
            since: if coupled {
                s.receiver.time.stable.max(s.tv.time.stable)
            } else {
                s.receiver.time.stable
            },
        }
    }
}

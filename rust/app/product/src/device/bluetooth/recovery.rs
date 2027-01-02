//! One schedule per Bluetooth role. Timers request only a link, never a
//! command, and a new attachment still needs all normal trust checks.
#[derive(Default)]
pub struct Recovery {
    input: Retry,
    player: Retry,
    pub suspensions: u32,
    pub network_changes: u32,
}

#[derive(Default)]
struct Retry {
    connected: bool,
    attempts: u8,
    due: Option<u64>,
    losses: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Input,
    Player,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Request(u8),
    Lost(u32),
    Attached(u8),
    Exhausted,
}

#[derive(Clone, Copy)]
pub enum State {
    Unselected,
    Waiting,
    Connected,
}

impl State {
    pub fn from_link(selected: bool, connected: bool) -> Self {
        if !selected {
            Self::Unselected
        } else if connected {
            Self::Connected
        } else {
            Self::Waiting
        }
    }
}

impl Retry {
    fn poll(&mut self, state: State, now: u64) -> Option<Event> {
        match state {
            State::Unselected => {
                *self = Self::default();
                None
            }
            State::Connected if !self.connected => {
                self.connected = true;
                self.due = None;
                Some(Event::Attached(std::mem::take(&mut self.attempts)))
            }
            State::Connected => None,
            State::Waiting if self.connected => {
                self.connected = false;
                self.losses = self.losses.saturating_add(1);
                self.due = Some(now.saturating_add(500));
                Some(Event::Lost(self.losses))
            }
            State::Waiting if self.due.is_some_and(|due| now < due) => None,
            State::Waiting => {
                // Only one request after a stall. Give the last request time
                // to finish before reporting the end of automatic retries.
                const WAITS: [u64; 5] = [1000, 2000, 4000, 8000, 16000];
                if let Some(delay) = WAITS.get(usize::from(self.attempts)) {
                    self.due = Some(now.saturating_add(*delay));
                    self.attempts += 1;
                    Some(Event::Request(self.attempts))
                } else if self.due.take().is_some() {
                    Some(Event::Exhausted)
                } else {
                    None
                }
            }
        }
    }
}

impl Recovery {
    pub fn suspend(&mut self) {
        self.suspensions = self.suspensions.saturating_add(1);
        for retry in [&mut self.input, &mut self.player] {
            *retry = Retry {
                losses: retry.losses,
                ..Default::default()
            };
        }
    }

    pub fn network_changed(&mut self) {
        self.network_changes = self.network_changes.saturating_add(1);
    }

    pub fn poll(&mut self, role: Role, state: State, now: u64) -> Option<Event> {
        match role {
            Role::Input => self.input.poll(state, now),
            Role::Player => self.player.poll(state, now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Event::*, Recovery, Role::*, State::*};

    #[test]
    fn independent_attempt_budgets_survive_network_flaps_and_long_stalls() {
        let mut r = Recovery::default();
        assert_eq!(r.poll(Input, Waiting, 0), Some(Request(1)));
        assert_eq!(r.poll(Player, Connected, 0), Some(Attached(0)));
        for (index, t) in [1000, 3000, 7000, 15000].into_iter().enumerate() {
            r.network_changed();
            assert_eq!(r.poll(Input, Waiting, t - 1), None);
            assert_eq!(r.poll(Input, Waiting, t), Some(Request(index as u8 + 2)));
            assert_eq!(r.poll(Player, Connected, t), None);
        }
        assert_eq!(r.poll(Input, Waiting, 31000), Some(Exhausted));
        assert_eq!(r.poll(Player, Waiting, 31000), Some(Lost(1)));
        assert_eq!(r.poll(Player, Waiting, 31499), None);
        assert_eq!(r.poll(Player, Waiting, 90000), Some(Request(1)));
        assert_eq!(r.poll(Player, Waiting, 90000), None);
        assert_eq!(r.poll(Input, Waiting, 90000), None);
        assert_eq!(r.poll(Input, Connected, 90001), Some(Attached(5)));
        r.suspend();
        for role in [Player, Input] {
            assert_eq!(r.poll(role, Waiting, 100000), Some(Request(1)));
            assert_eq!(r.poll(role, Connected, 100010), Some(Attached(1)));
            assert_eq!(r.poll(role, Unselected, 100020), None);
        }
        assert_eq!((r.suspensions, r.network_changes), (1, 4));
    }
}

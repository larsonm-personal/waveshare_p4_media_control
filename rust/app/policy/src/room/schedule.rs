use super::Room;

/// Only the native owner can supply these clocks (the storage task, setup
/// window, recorder, maintenance and display card). Zero means inactive.
#[derive(Default, Debug, Clone, Copy)]
pub struct Deadlines {
    pub setup: u64,
    pub attempt: u64,
    pub capture: u64,
    pub password: u64,
    pub display: u64,
    pub network: u64,
    pub level: u64,
    pub turns: u64,
    pub retry: Option<u64>,
    pub pending: bool,
    pub delivery: bool,
    pub watch: bool,
}
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Due {
    pub close_setup: bool,
    pub observe: bool,
    pub cancel_attempt: bool,
    pub flush: bool,
    pub notice: bool,
    pub retry: bool,
    pub scene_poll: bool,
    pub disconnected: bool,
    pub level: bool,
    pub password: bool,
    pub display: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Schedule {
    pub due: Due,
    pub delay: u32,
}

impl Room {
    /// The caller may peek before draining completions and before sleeping.
    /// Only the consuming pass can retire a timer. A receipt wins over a poll.
    pub fn schedule(&mut self, now: u64, d: Deadlines, consume: bool) -> Schedule {
        let expired = |time: u64| time != 0 && now >= time;
        let scene = self.scene.run != 0 && !self.busy && !d.delivery;
        let poll = scene && now >= self.scene.wake;
        let due = Due {
            close_setup: expired(d.setup),
            observe: expired(self.expiry),
            cancel_attempt: expired(d.attempt),
            flush: expired(self.flush),
            notice: expired(self.notice),
            retry: d.retry.is_some_and(|deadline| now >= deadline),
            scene_poll: poll && d.watch,
            disconnected: poll && !d.watch,
            level: expired(d.level) || expired(d.turns),
            password: expired(d.password),
            display: expired(d.display),
        };
        let mut wait = 250_u64;
        for time in [
            self.expiry,
            self.notice,
            self.flush,
            d.setup,
            d.attempt,
            d.password,
            d.display,
            d.capture,
            d.network,
            d.level,
            d.turns,
        ] {
            if time != 0 {
                wait = wait.min(time.saturating_sub(now));
            }
        }
        if let Some(at) = d.retry {
            wait = wait.min(at.saturating_sub(now));
        }
        if scene {
            wait = wait.min(self.scene.wake.saturating_sub(now));
        }
        if consume {
            if due.flush {
                self.flush = 0;
            }
            if due.notice {
                self.notice = 0;
            }
            if poll {
                self.scene.wake = 0;
            }
        }
        Schedule {
            due,
            delay: if d.pending { 1 } else { wait.max(1) as u32 },
        }
    }
}

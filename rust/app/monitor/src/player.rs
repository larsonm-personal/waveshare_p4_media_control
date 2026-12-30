//! A player report belongs to the receiver input that was current
//! for the entire read. Playback time advances only on a fresh report.
use super::{EXPIRY, Poll};
use puck_dial::model::{Face, Playback};

#[derive(Debug, Clone, Default)]
pub struct Player {
    pub clock: Playback,
    pub rate: f64,
    pub read_ms: u64,
    pub inactive: bool,
    pub audio_only: bool,
    pub status: String,
    pub notice: String,
    pub format: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    Attached,
    Idle,
    Inactive,
    Waiting,
    OtherInput,
    Expired,
}
impl Player {
    pub fn fresh(&self, t: u64) -> bool {
        t.checked_sub(self.clock.sampled_at)
            .is_some_and(|age| age.saturating_add(self.read_ms) < EXPIRY)
    }
    pub fn check(&self, receiver: &Poll, input: &str, now: u64) -> Match {
        if !receiver
            .current(now)
            .is_some_and(|z| z.view().can_read_signal() && z.input == input)
        {
            return Match::OtherInput;
        }
        if !self.fresh(now) {
            return Match::Expired;
        }
        // A read which began before a route change cannot follow the
        // previous input away and back again.
        if self.clock.sampled_at.saturating_sub(receiver.input_since()) <= self.read_ms {
            return Match::Waiting;
        }
        if self.inactive {
            Match::Inactive
        } else if self.status.is_empty() {
            Match::Idle
        } else {
            Match::Attached
        }
    }
    pub fn show_clock(&self, f: &mut Face, now: u64) {
        let mut s = self.clock;
        if s.playing && self.rate > 0. && s.duration > s.position {
            let extra = (now.saturating_sub(s.sampled_at) as f64 * self.rate) as u64;
            s.position += extra.min(s.duration - s.position);
        }
        f.show_playback(s, s.sampled_at);
    }
    pub fn show(&self, f: &mut Face, now: u64) {
        self.show_clock(f, now);
        f.audio.clone_from(&self.status);
        if !self.notice.is_empty() {
            f.audio.push_str("  /  ");
            f.audio.push_str(&self.notice);
        }
        let show_format = if self.audio_only {
            f.settings.show_audio
        } else {
            f.settings.show_video
        };
        if show_format {
            f.media_format.clone_from(&self.format);
        }
    }
}

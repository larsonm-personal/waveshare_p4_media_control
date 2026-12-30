//! Evaluate a whole set of receive clocks at one instant. In particular,
//! confirming the Shield connection cannot renew an old switch or codec.
//! No displayed value, driver object or reference survives this call.
use super::Room;
use crate::{
    assistant::Observation,
    scene::{MAX_AGE, PORTS, Power},
};

#[derive(Default, Clone, Copy)]
pub struct Samples {
    pub watch: bool,
    pub receiver: u64,
    pub tv: u64,
    pub shield: u64,
    pub assistant: u64,
    pub cast: u64,
    pub signal: u64,
    pub source: u64,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Quality {
    pub receiver: bool,
    pub tv: bool,
    pub shield: bool,
    pub assistant: bool,
    pub cast: bool,
    pub signal: bool,
    pub unavailable: [u64; PORTS / 64],
}

#[derive(Default)]
struct Window(u64);

impl Window {
    fn expires(&mut self, at: u64) {
        if self.0 == 0 || at < self.0 {
            self.0 = at;
        }
    }

    fn live(&mut self, now: u64, at: u64, lifetime: u64) -> bool {
        if at == 0 || at > now || now - at >= lifetime {
            return false;
        }
        self.expires(at.saturating_add(lifetime));
        true
    }
}

impl Room {
    /// Only a complete, ordered projection replaces the current expiry.
    /// The eight-second equipment clock includes the endpoint. Diagnostics
    /// and per-outlet observations expire at five seconds from read start.
    pub fn observe(
        &mut self,
        now: u64,
        samples: Samples,
        outlets: impl IntoIterator<Item = Option<Observation>>,
    ) -> Option<Quality> {
        let mut window = Window::default();
        let mut live = |at| samples.watch && window.live(now, at, 8001);
        let mut quality = Quality {
            receiver: live(samples.receiver),
            tv: live(samples.tv),
            shield: live(samples.shield),
            assistant: live(samples.assistant),
            cast: live(samples.cast),
            ..Default::default()
        };
        quality.signal = quality.receiver && window.live(now, samples.signal, MAX_AGE);
        let mut previous = None;
        for item in outlets {
            let item = item?;
            let slot = item.slot as usize;
            if slot >= PORTS || previous.is_some_and(|before| before >= slot) {
                return None;
            }
            previous = Some(slot);
            if !quality.assistant || item.current(samples.source, now) == Power::Unknown {
                quality.unavailable[slot / 64] |= 1 << (slot % 64);
            } else {
                window.expires(item.started.saturating_add(MAX_AGE));
            }
        }
        self.expiry = window.0;
        Some(quality)
    }
}

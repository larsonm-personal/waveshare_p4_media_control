//! Read-only receiver display and the separately armed one-step trial.
//! Both the desktop and P4 demos feed observations into these models.
use crate::live::{audio_signal, hdmi_signal};
use media_clients::denon::{Power, Reading, Zone};
use puck_policy::{
    menu::{Request, Session},
    model::{self, Face, Key, Playback, Screen, Settings, View},
};
pub mod step;
const EXPIRY: u64 = 6000;

pub fn idle(reason: &str, settings: Settings) -> Face {
    let mut f = Face {
        settings,
        observer: "DENON DIRECT".into(),
        source: "Main zone".into(),
        ..Face::default()
    };
    f.audio = if reason == "Connecting" {
        "Connecting"
    } else {
        "No data"
    }
    .into();
    if reason == "Reading expired" {
        f.notice = reason.into();
        f.warning = true;
    }
    f
}
pub fn describe(r: &Reading, settings: Settings) -> Face {
    let mut f = idle("", settings);
    let z = &r.zone;
    if z.power == Power::Standby {
        f.audio = "Standby".into();
        return f;
    }
    if !z.input.is_empty() {
        f.source.clone_from(&z.input);
    }
    if let Some(db) = z.db {
        f.show_db(db);
    }
    f.muted = z.muted.unwrap_or_default();
    f.audio = if settings.show_audio && !z.mode.is_empty() {
        format!("Mode  {}", z.mode)
    } else {
        String::new()
    };
    if let Some(s) = &r.signal {
        if settings.show_audio && !s.codec.is_empty() {
            f.detail = audio_signal(s);
            if s.channels.is_empty() {
                f.detail.insert_str(0, "Signal  ");
            }
        }
        let input = hdmi_signal(&s.hdmi_in, &s.hdr_in);
        let output = hdmi_signal(&s.hdmi_out, &s.hdr_out);
        fn value(text: &str) -> &str {
            if text.is_empty() { "--" } else { text }
        }
        if !s.hdr_in.is_empty() || !s.hdr_out.is_empty() {
            f.video = format!("{} > {}", value(&input), value(&output));
        } else if !input.is_empty() || !output.is_empty() {
            f.video = format!("In {}  /  Out {}", value(&input), value(&output));
        }
    }
    f
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Unavailable,
    Expired,
    Zone,
    Signal,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    #[default]
    Zone,
    Refresh,
    Details,
}
#[derive(Default, Clone, Debug)]
pub struct Poll {
    latest: Option<Reading>,
    next: Next,
    reason: Option<String>,
    due: u64,
    zone_at: u64,
    signal_at: u64,
    input_since: u64,
}
impl Poll {
    pub fn refresh(&mut self) {
        self.next = Next::Refresh;
    }
    pub fn due(&self, t: u64) -> bool {
        self.next != Next::Zone || t >= self.due
    }
    pub fn details(&self) -> Option<&Zone> {
        if self.next == Next::Details {
            Some(&self.latest.as_ref()?.zone)
        } else {
            None
        }
    }
    pub fn record(&mut self, mut result: Reading, start: u64, now: u64, poll_details: bool) {
        if start > now || now - start >= EXPIRY {
            self.failed("Reading expired", now);
            return;
        }
        let previous = self.current(now);
        let same = self.next == Next::Zone && previous.is_some_and(|z| z.same_source(&result.zone));
        if previous.is_none_or(|z| z.power != result.zone.power || z.input != result.zone.input) {
            self.input_since = now;
        }
        let details = self.next == Next::Details;
        self.next = Next::Zone;
        if !details {
            self.due = now + 2000;
        }
        if details || !poll_details {
            self.signal_at = start;
        } else {
            let age = now.saturating_sub(self.signal_at);
            if same && age < EXPIRY {
                result.signal = self.latest.take().and_then(|r| r.signal);
            }
            if result.zone.view().can_read_signal() && (!same || age >= 4000) {
                self.next = Next::Details;
            }
        }
        self.zone_at = start;
        self.latest = Some(result);
    }
    pub fn failed(&mut self, reason: &str, now: u64) {
        self.latest = None;
        self.reason = Some(reason.into());
        self.next = Next::Zone;
        self.due = now + 5000;
    }
    pub fn zone_started(&self) -> u64 {
        self.zone_at
    }
    pub fn input_since(&self) -> u64 {
        self.input_since
    }
    pub fn current(&self, t: u64) -> Option<&Zone> {
        let r = self.latest.as_ref()?;
        (t.saturating_sub(self.zone_at) < EXPIRY).then_some(&r.zone)
    }
    pub fn status(&self, t: u64) -> Status {
        let Some(r) = &self.latest else {
            return Status::Unavailable;
        };
        if self.current(t).is_none() {
            Status::Expired
        } else if r.signal.is_some() && t.saturating_sub(self.signal_at) < EXPIRY {
            Status::Signal
        } else {
            Status::Zone
        }
    }
    pub fn reading(&self, t: u64) -> Option<Reading> {
        let zone = self.current(t)?.clone();
        let signal = if self.status(t) == Status::Signal {
            self.latest.as_ref()?.signal.clone()
        } else {
            None
        };
        Some(Reading { zone, signal })
    }
    pub fn unavailable(&self, t: u64) -> &str {
        if self.status(t) == Status::Expired {
            "Reading expired"
        } else {
            self.reason.as_deref().unwrap_or("Connecting")
        }
    }
}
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
        if self.clock.sampled_at.saturating_sub(receiver.input_since) <= self.read_ms {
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
        if if self.audio_only {
            f.settings.show_audio
        } else {
            f.settings.show_video
        } {
            f.media_format.clone_from(&self.format);
        }
    }
}

#[derive(Default)]
pub struct Monitor {
    pub poll: Poll,
    pub face: Face,
    pub power: model::Power,
    menu: Session,
    shown: Status,
    started: Option<u64>,
    player: Option<(String, Player)>,
}
impl Monitor {
    pub fn new(now: u64) -> Self {
        let cfg = &crate::config::files::factory().model;
        let mut dial = Self::default();
        dial.power.accept(now, Key::Wake, false);
        dial.face.settings = cfg.policy;
        cfg.pages.install(&mut dial.face, "");
        dial.face.sync_settings();
        dial.compose(now);
        dial
    }
    pub fn begin(&mut self, start: u64) {
        self.started = Some(start);
    }
    pub fn pending(&self) -> bool {
        self.started.is_some()
    }
    pub fn attached(&self) -> bool {
        self.player.is_some()
    }
    pub fn finish(&mut self, result: Option<Reading>, now: u64, details: bool) {
        let Some(start) = self.started.take() else {
            return;
        };
        if let Some(result) = result {
            self.poll.record(result, start, now, details);
        } else {
            self.poll.failed("No data", now);
        }
        self.compose(now);
    }
    pub fn observe(&mut self, input: &str, player: Player, now: u64) -> Match {
        let result = player.check(&self.poll, input, now);
        match result {
            Match::Attached => self.player = Some((input.into(), player)),
            Match::Idle | Match::Inactive => self.player = None,
            _ => return result,
        }
        self.compose(now);
        result
    }
    pub fn compose(&mut self, now: u64) {
        self.shown = self.poll.status(now);
        let mut next = match self.poll.reading(now) {
            Some(ref r) => describe(r, self.face.settings),
            None => idle(self.poll.unavailable(now), self.face.settings),
        };
        if let Some((input, p)) = &self.player {
            if p.check(&self.poll, input, now) == Match::Attached {
                next.observer = "ROOM DIRECT".into();
                p.show(&mut next, now);
            } else {
                self.player = None;
            }
        }
        next.observer_settings = true;
        next.pages = self.face.pages.clone();
        next.view = self.face.view;
        next.list = self.face.list;
        next.screen = self.power.screen;
        self.face = next;
    }
    pub fn press(&mut self, k: Key, now: u64) {
        if self.power.accept(now, k, false) {
            self.face.edit(&mut self.menu, Request::Press(k));
        }
        self.compose(now);
    }
    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        if steps == 0 || !self.power.accept(now, Key::None, true) {
            return false;
        }
        let waking = self.face.screen != self.power.screen;
        self.face.screen = self.power.screen;
        if !self.face.scrolling() {
            return waking;
        }
        self.face.turn_list(&mut self.menu, steps);
        true
    }
    pub fn scroll(&mut self, pixels: i32, now: u64) {
        if self.power.accept(now, Key::None, false) {
            self.face.edit(&mut self.menu, Request::Scroll(pixels));
        }
    }
    pub fn tick(&mut self, now: u64) -> bool {
        let on = self.poll.current(now).is_some_and(|z| z.power == Power::On);
        self.power.update(now, on, &self.face.settings);
        if self.shown != self.poll.status(now)
            || self.face.screen != self.power.screen
            || self.player.as_ref().is_some_and(|(_, p)| !p.fresh(now))
        {
            self.compose(now);
            return true;
        }
        let Some((_, player)) = &self.player else {
            return false;
        };
        let f = &mut self.face;
        if !f.playing
            || f.progress < 0
            || player.rate <= 0.
            || f.view != View::Home
            || f.screen != Screen::Awake
        {
            return false;
        }
        let before = (f.time.clone(), f.progress);
        player.show_clock(f, now);
        before.0 != f.time || before.1 != f.progress
    }
}
#[cfg(any(feature = "fixtures", feature = "loopback", feature = "step"))]
pub mod fixture;
#[cfg(all(
    target_os = "espidf",
    any(feature = "loopback", feature = "step", feature = "ram-receiver")
))]
pub(crate) mod loopback;

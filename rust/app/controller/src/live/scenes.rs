//! Scene selection and dispatch. Only a poll can issue a command.
//! Delivery and disconnect events carry no new equipment evidence.
mod journal;
mod observations;
pub use journal::Sources;
use journal::{End, Journal};
mod report;
mod review;
pub use observations::{ScenePoll, SwitchFeedback};
pub use report::{SceneChange, SceneDisplay, SceneSample};

use super::{Effects, Order, Readings, TvReading};
use avr_control::Power as AvrPower;
use avr_control::owned::Reading as Receiver;
use puck_config::Config;
use puck_dial::model::Key;
use puck_policy::scene::MAX_AGE;
use puck_room::*;
use std::sync::Arc;

pub struct SceneEvent {
    pub run: u64,
    pub kind: SceneUpdate,
}
pub enum SceneUpdate {
    Poll(ScenePoll),
    Delivered { ticket: u64, receipt: Receipt },
    Disconnected,
}

pub struct Scenes {
    pub host: Host,
    shield: Power,
    live: review::Feed,
    journal: Journal,
}
impl Scenes {
    pub fn new(cfg: Arc<Config>) -> Self {
        Self {
            host: Host::new(cfg, true),
            shield: Power::Unknown,
            live: review::Feed::default(),
            journal: Journal::default(),
        }
    }
    pub fn install(&mut self, cfg: Arc<Config>) {
        let h = &mut self.host;
        if h.cfg.targets != cfg.targets || h.cfg.plan != cfg.plan {
            self.journal = Journal::default();
        }
        h.worker.install_outlets(cfg.switches().len());
        h.revision = h.revision.wrapping_add(1);
        h.seen = State::default();
        h.target = Default::default();
        h.routes = cfg.routes();
        h.cfg = cfg;
        self.live = review::Feed::default();
    }
    pub fn row(&self) -> u32 {
        self.host.progress().selection.row
    }
    pub fn pending(&self) -> bool {
        self.host.pending()
    }
    pub fn home_scene(&self, observed: Option<usize>) -> &str {
        let h = &self.host;
        if self.row() == 0 {
            h.cfg.scene_id(observed)
        } else if h.progress().status == Status::Confirmed && !h.shutting_down() {
            &h.target.id
        } else {
            ""
        }
    }
    pub fn select(&mut self, k: Key, now: u64) {
        let h = &mut self.host;
        let old = h.progress();
        let step = h.status().command;
        let audio = h.target.audio;
        match k {
            Key::CancelScene => h.cancel(now),
            Key::RetryOff => {
                if h.shutting_down() {
                    h.retry(now);
                }
            }
            _ => {
                let i = if k == Key::Off {
                    0
                } else if let Some(slot) = k.scene_slot() {
                    slot + 1
                } else {
                    return;
                };
                let cfg = h.cfg.clone();
                if let Some(t) = cfg.targets.get(i) {
                    h.select(t, now, i as u32 + 1);
                }
            }
        }
        if old.status == Status::Pending {
            if !h.pending() {
                self.journal.end(old, step, audio, End::Cancelled, now);
            } else if h.progress().run != old.run {
                self.journal.end(old, step, audio, End::Replaced, now);
            }
        }
    }
    pub fn follow(
        &mut self,
        readings: Readings<'_>,
        source: &TvSource,
        outlets: &State,
        now: u64,
        result: &mut Effects,
    ) {
        self.shield = readings.shield.on.map_or(Power::Unknown, on);
        let h = &mut self.host;
        if h.progress().status != Status::Confirmed {
            return;
        }
        // Display samples may withdraw a check mark. They never authorize a write.
        let mut display = State::default();
        if h.shutting_down() {
            display.switches.clone_from(&outlets.switches);
        }
        if let Some(r) = readings.receiver {
            display
                .receiver
                .record(on(r.zone.power == AvrPower::On), now, now);
            display
                .input
                .record(route_key(&r.zone.input).to_owned(), now, now);
        }
        display
            .tv
            .record(readings.tv.on.map_or(Power::Unknown, on), now, now);
        display.tv_source.record(source.clone(), now, now);
        h.observe(Some(&display), now);
        if let Some(change) = SceneChange::observed(h) {
            if change.outlet > 0 {
                self.blocked_line(now);
            }
            result.scene_change = Some(change);
        }
    }

    fn poll(
        &mut self,
        poll: &ScenePoll,
        reading: Option<&Receiver>,
        tv: TvReading<'_>,
        outlets: &State,
        now: u64,
        out: &mut Effects,
    ) {
        let h = &mut self.host;
        let empty = Receiver::default();
        let mut r = reading.unwrap_or(&empty).view();
        if reading.is_some() {
            poll.receiver(&mut h.seen, &mut r, now);
        } else {
            h.seen.receiver = Default::default();
            h.seen.input = Default::default();
            h.seen.codec = Default::default();
        }
        poll.devices(&mut h.seen, tv, outlets, h.cfg.switches().len(), now);
        let value = h.advance(&r, Command::default(), false, now, Some(poll.links()));
        self.journal.polled(h, &r, poll.sources, self.shield, now);
        let mut trace = SceneSample::new(h, self.shield, now);
        match h.progress().reason {
            Reason::Unlinked => trace.phase = "unlinked",
            Reason::Unavailable => trace.phase = "unavailable",
            _ => {
                if reading.is_some() && poll.signal != 0 && poll.signal <= now {
                    trace.signal_age = Some((now - poll.signal).min(MAX_AGE));
                    trace.guarded = r.signal.is_none();
                }
                let step = h.status();
                let cmd = step.command;
                if step.phase == Phase::Send {
                    out.scene_action = match cmd {
                        Command::Outlet(target) => h
                            .cfg
                            .switches()
                            .get(usize::from(target.slot))
                            .map(|role| Order::Outlet(role.id.clone(), target.on)),
                        Command::Receiver { on } => Some(Order::ReceiverPower(on)),
                        Command::Tv { on } => Some(Order::TvPower(on)),
                        Command::SelectInput => Some(Order::ReceiverInput(h.target.input.clone())),
                        Command::Audio(_) => value.map(|setting| {
                            trace.setting = audio_key(setting);
                            Order::Audio(setting)
                        }),
                        Command::None | Command::Observe(_) => None,
                    };
                }
            }
        }
        out.scene_sample = Some(Arc::new(trace));
    }
    pub fn update(
        &mut self,
        event: &SceneEvent,
        r: Option<&Receiver>,
        tv: TvReading<'_>,
        outlets: &State,
        now: u64,
        out: &mut Effects,
    ) {
        if !self.pending() || event.run != self.host.progress().run {
            return;
        }
        match &event.kind {
            SceneUpdate::Poll(poll) => self.poll(poll, r, tv, outlets, now, out),
            SceneUpdate::Disconnected => {
                out.disconnected = true;
                self.host.worker.disconnected();
            }
            SceneUpdate::Delivered { ticket, receipt } => {
                if self.host.delivery(*receipt, now, *ticket) {
                    self.journal.received(*receipt);
                }
            }
        }
        let progress = self.host.progress();
        let end = match progress.status {
            Status::Blocked => {
                self.blocked_line(now);
                End::Blocked
            }
            Status::Confirmed => End::Confirmed,
            _ => return,
        };
        self.journal.end(
            progress,
            self.host.status().command,
            self.host.target.audio,
            end,
            now,
        );
    }
}

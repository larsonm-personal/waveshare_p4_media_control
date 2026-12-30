use crate::{
    config::Config,
    room::{Log, half_db},
};
use media_clients::denon::{Command as Avr, Zone};
use puck_policy::{
    model::{Face, Screen, db_text},
    rehearsal::*,
};

pub struct Volume {
    encoder: Encoder,
    pub display: Display,
    input: String,
    min: f64,
    max: f64,
}
impl Volume {
    pub fn new(cfg: &Config) -> Self {
        let mut me = Self {
            encoder: Encoder::default(),
            display: Display::default(),
            input: String::new(),
            min: cfg.min_db,
            max: cfg.max_db,
        };
        me.select();
        me
    }
    fn change(&mut self, e: Event, now: u64) {
        self.display = self.encoder.update(e, now).unwrap_or_default();
    }
    fn select(&mut self) {
        self.change(
            Event::Select {
                floor: half_db(self.min).unwrap(),
                ceiling: half_db(self.max).unwrap(),
            },
            0,
        );
    }
    pub fn pending(&self) -> bool {
        !self.input.is_empty() && (self.display.confirmed.is_none() || self.display.pending)
    }
    pub fn turn(&mut self, steps: i32, waking: bool, now: u64, log: &mut Log) {
        if waking {
            self.change(Event::Turn { steps, waking }, now);
            if self.display.accepted {
                log.line(now, "Checking Denon volume after wake");
                return;
            }
        }
        self.change(
            Event::Turn {
                steps,
                waking: false,
            },
            now,
        );
        if !self.display.accepted
            && !self.display.pending
            && let Some(level) = self.display.confirmed
        {
            let db = f64::from(level.half_db) / 2.;
            log.volume(now, db, db, "room model");
        }
    }
    pub fn toggle(&mut self, now: u64) {
        self.change(Event::Toggle, now);
    }
    pub fn update(
        &mut self,
        z: Option<&Zone>,
        available: bool,
        screen: Screen,
        now: u64,
        log: &mut Log,
    ) -> Option<Avr> {
        let Some(z) = z.filter(|z| !z.input.is_empty()) else {
            if !self.input.is_empty() {
                self.input.clear();
                self.change(Event::Clear, now);
            }
            return None;
        };
        let recovering = self.input == z.input && self.display.confirmed.is_none();
        if self.input != z.input {
            self.input.clone_from(&z.input);
            self.select();
        }
        if screen != Screen::Awake && !self.pending() {
            return None;
        }
        let before = self.display;
        let sample =
            z.db.and_then(half_db)
                .zip(z.muted)
                .filter(|_| available)
                .map(|(half_db, muted)| Level { half_db, muted });
        self.change(Event::Poll(sample), now);
        let d = self.display;
        let reported = recovering || before.waiting && (!d.waiting || d.change.is_some());
        if (before.waiting || before.wake.is_some()) && d.confirmed.is_none() && d.wake.is_none() {
            log.line(now,format!("Denon level timed out after {TIMEOUT_MS} ms. Cleared pending turns. Refreshing without retry."));
        } else if let Some(level) = d.confirmed
            && reported
        {
            log.line(
                now,
                format!(
                    "Denon reported {:.1} dB, mute {}",
                    f64::from(level.half_db) / 2.,
                    if level.muted { "on" } else { "off" }
                ),
            );
        }
        d.change.map(|c| match c {
            Command::Volume(db) => Avr::SetVolume(f64::from(db) / 2.),
            Command::Mute(m) => Avr::SetMute(m),
        })
    }
    pub fn show(&self, f: &mut Face) {
        f.muted = false;
        let Some(level) = self.display.confirmed.filter(|_| f.controls.volume) else {
            if f.controls.volume && f.notice.is_empty() {
                f.notice = "Checking volume".into();
            }
            f.controls.volume = false;
            f.volume = "--".into();
            f.units.clear();
            f.level = 0;
            return;
        };
        let db = f64::from(level.half_db) / 2.;
        f.db_range(db, self.max, self.min);
        f.muted = level.muted;
        if !f.notice.is_empty() {
            return;
        }
        if self.display.pending
            && let Some(target) = self.display.target
        {
            f.notice = if target.muted != level.muted {
                if target.muted { "Muting" } else { "Unmuting" }.into()
            } else {
                format!("Target  {} dB", db_text(f64::from(target.half_db) / 2.))
            };
        } else if !level.muted {
            if db == self.max {
                f.notice = "Maximum volume".into();
            }
            if db == self.min {
                f.notice = "Minimum volume".into();
            }
        }
    }
}

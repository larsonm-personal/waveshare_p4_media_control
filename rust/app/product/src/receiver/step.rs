//! One guarded downward gesture. Only Dispatch creates a write. Any
//! follow-up polls are observations, even after an ambiguous response.
use super::{Face, Key, Power, Reading, View, Zone, describe, idle};
use crate::room::Log;
use media_clients::denon::{Command, Input, Receiver, SendResult};
use puck_policy::{
    model::db_text,
    trial::{self, Event, Outcome, Phase, Report, Trial},
};

#[derive(Debug)]
pub struct Write {
    pub before: Zone,
    pub db: f64,
    pub deadline: u64,
}
pub struct Reply {
    pub zone: Option<Zone>,
    pub write: Option<SendResult>,
}
pub fn perform(receiver: &mut Receiver, job: Option<Write>) -> Reply {
    perform_until(receiver, job, || false)
}
pub fn perform_until(
    receiver: &mut Receiver,
    job: Option<Write>,
    cancelled: impl Fn() -> bool,
) -> Reply {
    let write = job.map(|step| {
        receiver.send_if_unchanged(
            Command::SetVolume(step.db),
            &step.before,
            step.deadline,
            cancelled,
            None,
        )
    });
    let zone = if write == Some(SendResult::Skipped) {
        None
    } else {
        receiver.read_zone()
    };
    Reply { zone, write }
}

pub struct Step {
    pub face: Face,
    pub log: Log,
    pub elapsed: String,
    pub status: String,
    pub note: String,
    pub can_arm: bool,
    owner: Trial,
    report: Report,
    latest: Option<Zone>,
    start: f64,
    target: f64,
    message: String,
    rehearsal: bool,
}
fn half(db: f64) -> Option<i32> {
    (db.is_finite() && (-80.0..=18.0).contains(&db) && (db * 2.).fract() == 0.)
        .then_some((db * 2.) as i32)
}
impl Step {
    pub fn new(start: f64, rehearsal: bool) -> Option<Self> {
        let mut owner = Trial::default();
        let report = owner.apply(Event::Start(half(start)?), 0)?;
        if report.outcome == Outcome::Invalid {
            return None;
        }
        let mut s = Self {
            face: Face::default(),
            log: Log::default(),
            elapsed: String::new(),
            status: String::new(),
            note: String::new(),
            can_arm: false,
            owner,
            report,
            latest: None,
            start,
            target: f64::from(report.target) * 0.5,
            message: "Connecting".into(),
            rehearsal,
        };
        crate::config::files::factory()
            .model
            .pages
            .install(&mut s.face, "");
        s.log.line(
            0,
            "Denon step trial. One guarded HTTP write, no write retries.",
        );
        s.refresh(0);
        Some(s)
    }
    pub fn arm(&mut self, now: u64) {
        self.send(Event::Arm, now, "");
    }
    pub fn cancel(&mut self, now: u64) {
        self.send(Event::Cancel, now, "");
    }
    pub fn press(&mut self, key: Key, now: u64) {
        match key {
            Key::ArmStep => self.arm(now),
            Key::CancelStep => self.cancel(now),
            Key::Quieter => {
                self.turn(-1, now);
            }
            _ => (),
        }
        self.refresh(now);
    }
    pub fn turn(&mut self, steps: i32, now: u64) -> bool {
        self.send(Event::Turn(steps), now, "");
        self.refresh(now)
    }
    pub fn due(&self, now: u64) -> bool {
        self.report.phase == Phase::Queued || now >= self.report.next_read
    }
    pub fn dispatch(&mut self, now: u64) -> Option<Write> {
        self.send(Event::Dispatch, now, "");
        if self.report.outcome != Outcome::Dispatch {
            return None;
        }
        let before = self.latest.clone()?;
        let input = Input::from_source(&before.input).map_or("main zone", Input::label);
        self.log.line(
            now,
            format!(
                "Checking Denon {input} before one step from {} to {} dB",
                db_text(self.start),
                db_text(self.target)
            ),
        );
        Some(Write {
            before,
            db: self.target,
            deadline: self.report.deadline,
        })
    }
    pub fn finish(&mut self, reply: Reply, start: u64, now: u64) {
        match reply.write {
            Some(SendResult::Skipped) => {
                self.send(Event::Skipped, now, "");
                return;
            }
            Some(SendResult::Acknowledged) => self.log.volume(now, self.start, self.target, "HTTP"),
            Some(SendResult::Uncertain) => self.send(Event::Failure, now, "Reply lost"),
            None => (),
        }
        if let Some(zone) = reply.zone {
            self.record(zone, start, now);
        } else if reply.write != Some(SendResult::Uncertain) {
            self.send(
                Event::Failure,
                now,
                if reply.write.is_some() {
                    "Readback failed"
                } else {
                    "Receiver unavailable"
                },
            );
        }
    }
    pub fn record(&mut self, z: Zone, start: u64, now: u64) {
        let same = self
            .latest
            .as_ref()
            .is_some_and(|p| p.same_source(&z) && p.muted == z.muted);
        let reading = trial::Reading {
            sampled: start,
            half_db: z.db.and_then(half),
            audible: z.view().can_read_signal() && z.muted == Some(false),
            same_source: same,
        };
        let next = self.owner.apply(Event::Observe(reading), now).unwrap();
        let locked = matches!(self.report.phase, Phase::Stopped | Phase::Confirmed)
            || next.outcome == Outcome::Timeout;
        let observed = z.db.filter(|_| {
            next.replace
                && locked
                && z.view().can_read_signal()
                && self.latest.as_ref().is_none_or(|p| p.db != z.db)
        });
        if next.replace {
            self.latest = Some(z);
        }
        self.receive(next, now, if next.expired { "Reading expired" } else { "" });
        if let Some(db) = observed {
            self.log.line(
                now,
                format!("Denon now reports {} dB. Controls locked.", db_text(db)),
            );
        }
    }
    fn send(&mut self, e: Event, now: u64, reason: &str) {
        let r = self.owner.apply(e, now).unwrap();
        self.receive(r, now, reason);
    }
    fn receive(&mut self, r: Report, now: u64, reason: &str) {
        self.report = r;
        if r.valid_until == 0 {
            self.latest = None;
        }
        if r.phase == Phase::Watching && !reason.is_empty() {
            self.message = reason.into();
        }
        let detail = match r.outcome {
            Outcome::Armed => {
                self.log.line(now, "Armed one downward step");
                return;
            }
            Outcome::ReadAgain => {
                self.log.line(
                    now,
                    format!(
                        "Scheduled readback retry {}/2 in {} ms. No write retry.",
                        r.retries,
                        r.next_read.saturating_sub(now)
                    ),
                );
                return;
            }
            Outcome::Timeout => "Denon confirmation timed out. No write retry.".into(),
            Outcome::Confirmed => format!("Denon confirmed {} dB", db_text(self.target)),
            Outcome::Unconfirmed => "Denon level not confirmed. No write retry.".into(),
            Outcome::ChangedSource => "Denon source, mode or mute changed. No write retry.".into(),
            Outcome::Skipped => "Denon guard rejected the change. No step sent.".into(),
            Outcome::Failed => format!("Denon request failed. No write retry. {reason}."),
            _ => return,
        };
        if self.elapsed.is_empty() {
            self.elapsed = format!("{} ms", now.saturating_sub(r.requested));
            self.log
                .line(now, format!("{detail} ({} from gesture)", self.elapsed));
        } else {
            self.log.line(now, detail);
        }
        if r.outcome != Outcome::Confirmed {
            self.message = if r.outcome == Outcome::Skipped {
                "No step sent"
            } else {
                "Not confirmed"
            }
            .into();
        }
    }
    pub fn current(&self, now: u64) -> Option<&Zone> {
        self.latest
            .as_ref()
            .filter(|_| now < self.report.valid_until)
    }
    pub fn refresh(&mut self, now: u64) -> bool {
        self.send(Event::Tick, now, "");
        let r = self.report;
        let zone = self.latest.as_ref().filter(|_| now < r.valid_until);
        self.status = if self.latest.is_some() {
            "Reading expired".into()
        } else {
            self.message.clone()
        };
        let mut f = if let Some(z) = zone {
            describe(
                &Reading {
                    zone: z.clone(),
                    signal: None,
                },
                self.face.settings,
            )
        } else {
            idle(&self.status, self.face.settings)
        };
        f.pages = self.face.pages.clone();
        f.observer.clear();
        f.view = View::Step;
        f.detail = format!("Target  {} dB", db_text(self.target));
        f.notice.clear();
        f.warning = false;
        self.can_arm = false;
        self.note = format!("Start at {} dB", db_text(self.start));
        let seconds = r.deadline.saturating_sub(now).div_ceil(1000);
        match r.phase {
            Phase::Watching => {
                self.can_arm = zone.is_some() && r.at_start;
                if let Some(z) = zone {
                    self.status = if z.power == Power::Standby {
                        "Standby"
                    } else if z.muted == Some(true) {
                        "Muted"
                    } else if z.muted.is_none() || z.db.is_none() || z.input.is_empty() {
                        "Incomplete reading"
                    } else if self.can_arm {
                        "Ready to arm"
                    } else {
                        "Level differs"
                    }
                    .into();
                }
            }
            Phase::Armed => {
                f.controls.volume = zone.is_some() && r.at_start && now < r.deadline;
                self.status = "Armed".into();
                self.note = format!("Turn down within {seconds} s");
            }
            Phase::Queued | Phase::Checking => {
                self.status = "Checking".into();
                self.note = "Waiting for the main zone".into();
            }
            Phase::Confirmed => {
                self.status = "Step confirmed".into();
                if zone.is_some_and(|z| {
                    z.power == Power::On && z.db.is_some_and(|db| db != self.target)
                }) {
                    self.status = format!("Confirmed {} dB", db_text(self.target));
                    f.detail = "Level changed".into();
                }
                self.note = if zone.is_some() {
                    format!("{} / controls locked", self.elapsed)
                } else {
                    "Receiver offline / locked".into()
                };
            }
            Phase::Stopped => {
                self.status.clone_from(&self.message);
                self.note = "Check receiver / no retry".into();
                f.warning = true;
            }
            Phase::New => unreachable!(),
        }
        f.audio.clone_from(&self.status);
        if self.rehearsal {
            if self.can_arm {
                f.step_action = Key::ArmStep;
            }
            if f.controls.volume {
                f.step_action = Key::CancelStep;
                f.audio.push_str(&format!("  {seconds} s"));
            }
        }
        let redraw = self.face.volume != f.volume
            || self.face.audio != f.audio
            || self.face.step_action != f.step_action
            || self.face.source != f.source
            || self.face.muted != f.muted
            || self.face.detail != f.detail;
        self.face = f;
        redraw
    }
}

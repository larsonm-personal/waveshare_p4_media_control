//! The newest command owns one visible receipt. An equipment reply can
//! update it, but can never create a new press, grant or retry.
use super::*;
use puck_policy::{
    direct::{self, LightingResult, Report},
    level::{Decision, Stop},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pending,
    Sent,
    Accepted,
    Confirmed,
    Blocked,
    Uncertain,
    Cancelled,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sent => "sent",
            Self::Accepted => "accepted",
            Self::Confirmed => "confirmed",
            Self::Blocked => "blocked",
            Self::Uncertain => "uncertain",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub id: u32,
    pub stage: Stage,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Key,
    Direct,
    Light,
    Level,
    Deferred,
}

#[derive(Default)]
pub(super) struct Feedback {
    next: u32,
    pub notice: Option<Notice>,
    pending: Option<Source>,
    place: Option<(View, &'static str)>,
    started: bool,
    until: u64,
}

impl Feedback {
    fn start(&mut self, source: Source, stage: Stage, text: &str) {
        self.next = self.next.wrapping_add(1).max(1);
        self.notice = Some(Notice {
            id: self.next,
            stage,
            text: text.into(),
        });
        self.pending = (stage == Stage::Pending).then_some(source);
        self.started = true;
        self.until = 0;
    }
    fn update(&mut self, source: Source, stage: Stage, text: &str) {
        if self.pending != Some(source) {
            return;
        }
        let Some(n) = &mut self.notice else { return };
        if stage != Stage::Pending {
            self.pending = None;
        }
        n.stage = stage;
        n.text.clear();
        n.text.push_str(text);
        self.until = 0;
    }

    pub fn reset(&mut self) {
        *self = Self {
            next: self.next,
            ..Default::default()
        };
    }
    pub fn blocked(&mut self, reason: &str) {
        self.start(Source::Key, Stage::Blocked, reason);
    }
    pub fn already(&mut self) {
        self.start(Source::Key, Stage::Confirmed, "Already set");
    }
    pub fn key(&mut self) -> u32 {
        self.start(Source::Key, Stage::Pending, "Sending key...");
        self.next
    }
    pub fn reply(&mut self, id: u32, result: Outcome) {
        if self.next != id {
            return;
        }
        let (stage, label) = match result {
            Outcome::Sent => (Stage::Sent, "Key sent"),
            Outcome::Accepted => (Stage::Accepted, "Key accepted"),
            Outcome::Confirmed => (Stage::Confirmed, "Confirmed"),
            Outcome::Unchanged => (Stage::Confirmed, "Already set"),
            Outcome::Refused => (Stage::Blocked, "Request refused"),
            Outcome::Uncertain => (Stage::Uncertain, "Check device first"),
            _ => (Stage::Blocked, "Check device link"),
        };
        self.update(Source::Key, stage, label);
    }

    pub fn cancel_level(&mut self) {
        self.update(Source::Level, Stage::Cancelled, "Check level first");
        self.update(Source::Deferred, Stage::Cancelled, "Turn cancelled");
    }
    pub fn level(&mut self, decision: Decision, pressed: bool, deferred: bool) {
        if pressed && deferred {
            self.start(Source::Deferred, Stage::Pending, "Waiting for Denon");
            return;
        }
        if self.pending == Some(Source::Deferred) {
            if deferred {
                return;
            }
            if matches!(
                decision,
                Decision::Write(_) | Decision::Read(0) | Decision::Stop(_)
            ) {
                self.pending = Some(Source::Level);
            } else {
                return self.cancel_level();
            }
        }
        let (stage, text) = match decision {
            Decision::Write(_) => (Stage::Pending, "Setting level..."),
            Decision::Read(_) => (Stage::Pending, "Checking level..."),
            Decision::Confirmed => (Stage::Confirmed, "Level confirmed"),
            Decision::None => return,
            Decision::Stop(why) => match why {
                Stop::LimitMissing => (Stage::Blocked, "Set volume limit"),
                Stop::Limit => (Stage::Blocked, "At volume limit"),
                Stop::Unavailable | Stop::Blocked => (Stage::Blocked, "Check receiver"),
                Stop::Busy => (Stage::Blocked, "Wait for receiver"),
                Stop::Unchanged => (Stage::Blocked, "Level unchanged"),
                Stop::External => (Stage::Uncertain, "Level changed"),
                Stop::Expired | Stop::Uncertain | Stop::Source => {
                    (Stage::Uncertain, "Check level first")
                }
            },
        };
        if pressed {
            self.start(Source::Level, stage, text);
        } else {
            self.update(Source::Level, stage, text);
        }
    }

    pub fn direct(&mut self, report: Report, pressed: bool) {
        use direct::Outcome::*;
        if pressed {
            if report.effect == direct::Effect::Activate {
                return self.start(Source::Light, Stage::Pending, "Sending lights...");
            }
            if !report.selected {
                return self.blocked("Check device link");
            }
            self.start(Source::Direct, Stage::Pending, "Checking state...");
        } else if let Some(answer) = report.light_outcome {
            let (stage, text) = match answer {
                LightingResult::Accepted => (Stage::Accepted, "Lights accepted"),
                LightingResult::Refused => (Stage::Blocked, "Check lights link"),
                LightingResult::Uncertain => (Stage::Uncertain, "Check lights first"),
            };
            self.update(Source::Light, stage, text);
        }
        let result = match report.outcome {
            None | Ignored if !pressed => report.previous,
            other => other,
        };
        let (stage, label) = match result {
            Already => (Stage::Confirmed, "Already set"),
            Confirmed => (Stage::Confirmed, "State confirmed"),
            Cancelled => (Stage::Cancelled, "Check cancelled"),
            Refused | Blocked => (Stage::Blocked, "Check device link"),
            Changed | Unavailable | Timeout => (Stage::Uncertain, "Check state first"),
            _ => return,
        };
        self.update(Source::Direct, stage, label);
    }
}

impl Dial {
    pub fn expects_key(&self, id: u32) -> bool {
        self.feedback.next == id && self.feedback.pending == Some(Source::Key)
    }
    pub(super) fn show_feedback(&mut self, now: u64) {
        let f = &mut self.feedback;
        let place = (self.face.view, self.panel.role());
        if f.started {
            f.started = false;
            f.place = (self.pending.handset.is_empty() || self.notify).then_some(place);
        }
        if f.place != Some(place) {
            f.place = None;
        }
        // A configured switch or receiver check can span several polls.
        // Respect its policy deadline instead of timing out the display first.
        if f.pending == Some(Source::Direct)
            && let Some(due) = self.direct.control.deadline()
        {
            f.until = f.until.max(due.saturating_add(1));
        }
        if f.until != 0 && now >= f.until {
            if let Some(source) = f.pending {
                f.update(source, Stage::Uncertain, "Check device first");
            } else {
                if self.panel.viewing() && f.place.is_some() {
                    self.panel.feedback("");
                }
                return f.reset();
            }
        }
        let Some(n) = &f.notice else { return };
        if f.until == 0 {
            f.until = now.saturating_add(match n.stage {
                Stage::Pending => 6000,
                Stage::Uncertain | Stage::Blocked | Stage::Cancelled => 3500,
                _ => 1800,
            });
        }
        let left = f.until.saturating_sub(now);
        if self.delay == 0 || left < self.delay {
            self.delay = left;
        }
        if f.place.is_none() || self.scene.pending() {
            return;
        }
        if self.panel.viewing() {
            if !self.panel.held() {
                self.panel.feedback(&n.text);
            }
        } else if self.face.on_ring() || self.face.view == View::Keypad {
            self.face.warning = matches!(
                n.stage,
                Stage::Uncertain | Stage::Blocked | Stage::Cancelled
            );
            self.face.notice.clone_from(&n.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use puck_policy::level::Command;

    fn stage(receipt: &Feedback) -> Stage {
        receipt.notice.as_ref().unwrap().stage
    }

    #[test]
    fn old_keys_and_worker_replies_cannot_claim_a_new_press() {
        let mut f = Feedback::default();
        let old = f.key();
        let key = f.key();
        f.reply(old, Outcome::Sent);
        assert_eq!(stage(&f), Stage::Pending);
        f.reply(key, Outcome::Sent);
        f.reply(key, Outcome::Confirmed);
        assert_eq!(stage(&f), Stage::Sent);
        f.reset();
        let next = f.key();
        assert_ne!(next, old);
        f.reply(key, Outcome::Sent);
        f.reply(next, Outcome::Uncertain);
        f.reply(next, Outcome::Sent);
        assert_eq!(stage(&f), Stage::Uncertain);
    }
    #[test]
    fn only_fresh_policy_confirmation_finishes_a_turn() {
        let mut f = Feedback::default();
        let write = Decision::Write(Command::Volume(-80));
        f.level(write, true, false);
        let id = f.next;
        f.level(Decision::Read(1), false, false);
        assert_eq!(stage(&f), Stage::Pending);
        f.level(Decision::Confirmed, false, false);
        assert_eq!(stage(&f), Stage::Confirmed);
        assert_eq!(f.next, id);
        f.level(write, true, false);
        f.level(Decision::None, true, true);
        let queued = f.next;
        f.level(Decision::Confirmed, false, true);
        assert_eq!(stage(&f), Stage::Pending);
        f.level(write, false, false);
        assert_eq!(f.next, queued);
        f.cancel_level();
        f.level(Decision::Confirmed, false, false);
        assert_eq!(stage(&f), Stage::Cancelled);
        f.level(Decision::Stop(Stop::LimitMissing), true, false);
        assert_eq!(stage(&f), Stage::Blocked);
        f.level(write, true, false);
        f.level(Decision::Stop(Stop::Uncertain), false, false);
        assert_eq!(stage(&f), Stage::Uncertain);
    }

    #[test]
    fn lighting_acceptance_is_not_state_confirmation() {
        let mut f = Feedback::default();
        f.direct(
            Report {
                effect: direct::Effect::Activate,
                ..Default::default()
            },
            true,
        );
        f.direct(
            Report {
                light_outcome: Some(LightingResult::Accepted),
                ..Default::default()
            },
            false,
        );
        assert_eq!(stage(&f), Stage::Accepted);
        f.direct(
            Report {
                selected: true,
                previous: direct::Outcome::Confirmed,
                ..Default::default()
            },
            true,
        );
        assert_eq!(stage(&f), Stage::Pending);
        f.direct(
            Report {
                outcome: direct::Outcome::Timeout,
                ..Default::default()
            },
            false,
        );
        assert_eq!(stage(&f), Stage::Uncertain);
    }

    #[test]
    fn a_rejected_press_cannot_claim_the_previous_targets_readback() {
        let mut f = Feedback::default();
        f.direct(
            Report {
                previous: direct::Outcome::Confirmed,
                satisfied: true,
                outcome: direct::Outcome::Ignored,
                ..Report::default()
            },
            true,
        );
        assert_eq!(stage(&f), Stage::Blocked);
    }

    #[test]
    fn a_missing_delivery_expires_without_replay_or_covering_another_page() {
        let mut dial = Dial::new(None, None);
        let id = dial.feedback.key();
        dial.show_feedback(10);
        assert_eq!(dial.delay, 6000);
        dial.face.view = View::Settings;
        dial.face.notice.clear();
        dial.show_feedback(6010);
        assert_eq!(stage(&dial.feedback), Stage::Uncertain);
        assert!(!dial.expects_key(id));
        dial.face.view = View::Home;
        dial.show_feedback(6100);
        assert!(dial.face.notice.is_empty());
        dial.show_feedback(9510);
        assert!(dial.feedback.notice.is_none());
        assert!(dial.pending.action.is_none());
    }
}

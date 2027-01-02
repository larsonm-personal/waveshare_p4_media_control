//! Keep two small in-memory summaries, independent of the public event
//! ring. History uses device numbers. These labels are only for the
//! signed-in dashboard and the local dial. Nothing survives a reboot.
mod changes;
mod skips;
use super::*;
use crate::prelude::*;
use puck_config::{AudioTargets, SceneTarget};
use puck_dial::model::{Row, Scene};
use puck_policy::scene::{SourceNote, Stage, World};
use skips::Skips;

const EXAMPLES: usize = 8;

/// Subscription identities are distinct from sample times. A new source
/// at the same address cannot explain what happened to an old command.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Sources {
    pub receiver: u32,
    pub tv: u32,
    pub assistant: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Cancelled,
    Replaced,
    Blocked,
    Confirmed,
}

#[derive(Default)]
struct Checks {
    count: usize,
    names: Vec<Command>,
    skipped: Skips,
    unresolved: Option<Command>,
    sources: Sources,
    // Context only. Player power is never a route prerequisite or a scene action.
    shield: Power,
}

impl Checks {
    fn matched(&mut self, cmd: Command) {
        // A cached value preceding the last send may resemble a match.
        if self.unresolved == Some(cmd) {
            return;
        }
        self.count += 1;
        if self.names.len() < EXAMPLES {
            self.names.push(cmd);
        }
    }

    fn read(&mut self, h: &Host, r: &avr_control::Reading<'_>, now: u64) {
        self.count = 0;
        self.names.clear();
        let target = &h.target;
        let seen = &h.seen;
        for (power, current, cmd) in [
            (
                target.receiver,
                &seen.receiver,
                Command::Receiver {
                    on: target.receiver == Power::On,
                },
            ),
            (
                target.tv,
                &seen.tv,
                Command::Tv {
                    on: target.tv == Power::On,
                },
            ),
        ] {
            if power != Power::Unknown && power == current.at(now) {
                self.matched(cmd);
            }
        }
        let snapshot = Snapshot {
            cfg: &h.cfg,
            target,
            state: seen,
            now,
        };
        let Some(plan) = snapshot.plan(h.linked) else {
            return;
        };
        let path = plan.power_path(&snapshot.seen());
        let input = h.evidence.input == SourceNote::Matched
            && path.receiver == Power::On
            && seen.input.time.at_least(path.since);
        let port = h.evidence.port == SourceNote::Matched;
        if input {
            self.matched(Command::SelectInput);
        }
        if port {
            self.matched(Command::Observe(Device::TvInput));
        }
        if path.receiver == Power::On && (!plan.check_input || input) && (!plan.check_port || port)
        {
            for (setting, value) in target.audio.commands() {
                match r.matches(value) {
                    Some(true) => self.matched(Command::Audio(setting)),
                    None if h.progress().status == Status::Confirmed => {
                        self.skipped.skip_sound(Command::Audio(setting))
                    }
                    _ => {}
                }
            }
        }
        for stage in [Stage::Entry, Stage::After] {
            for task in snapshot.tasks(stage) {
                let goal = task.outlet;
                let slot = usize::from(goal.slot);
                if !self.skipped.outlet(stage, slot) && seen.outlet(slot).at(now) == on(goal.on) {
                    self.matched(Command::Outlet(goal));
                }
            }
        }
    }
}

struct ResultCard {
    run: u64,
    slot: usize,
    at: u64,
    end: End,
    reason: Reason,
    stopped: Command,
    checks: Checks,
    audio: AudioTargets,
}

impl ResultCard {
    fn state(&self) -> &'static str {
        match self.end {
            End::Cancelled => "cancelled",
            End::Replaced => "replaced",
            End::Confirmed if self.checks.skipped.count > 0 => "partial",
            End::Confirmed => "confirmed",
            End::Blocked if self.checks.unresolved.is_some() => "uncertain",
            End::Blocked if self.checks.count > 0 => "partial",
            End::Blocked => "blocked",
        }
    }

    fn message(&self, cfg: &Config) -> (&'static str, &'static str) {
        match self.end {
            End::Cancelled => ("Cancelled", "Check the room before choosing again."),
            End::Replaced => ("Replaced by another scene", "Check the newer scene."),
            End::Confirmed if self.checks.skipped.count == 0 => {
                ("Confirmed", "All requested checks passed.")
            }
            End::Confirmed => {
                let tasks = &cfg.targets[self.slot].switches;
                let skipped = &self.checks.skipped;
                let reason = if self.checks.count == 0
                    && skipped.count == tasks.before.len() + tasks.after_route.len()
                {
                    "All steps skipped"
                } else {
                    "Finished with skips"
                };
                (reason, skipped.advice())
            }
            End::Blocked => match self.reason {
                Reason::Unavailable => (
                    "TV power unavailable",
                    "Set power on the TV, then try again.",
                ),
                Reason::Unlinked => (
                    "Link needed",
                    "Open equipment setup to check the missing link.",
                ),
                Reason::Disconnected => (
                    "Connection lost",
                    "Check Wi-Fi, then wait for fresh readings.",
                ),
                Reason::Interlock => (
                    "Power command withheld",
                    "Check that this protected outlet is off before retrying.",
                ),
                Reason::NotSent => (
                    "Command not sent",
                    "Check the receiver and fresh readings before trying again.",
                ),
                Reason::Refused => (
                    "Request refused",
                    "Check equipment access and the current state.",
                ),
                _ => match self.stopped.device() {
                    Device::Outlet
                        if self.stopped.outlet().is_some_and(|t| {
                            cfg.plan
                                .before_power_change
                                .iter()
                                .any(|g| g.slot == t.slot as usize && !t.on)
                        }) =>
                    {
                        (
                            "Standby guard not confirmed",
                            "Check that the protected outlets are off before retrying.",
                        )
                    }
                    Device::Outlet => (
                        "Switch not confirmed",
                        "Check the switch and its Home Assistant link.",
                    ),
                    Device::TvInput => (
                        "TV input not confirmed",
                        "Select the requested HDMI input on the TV.",
                    ),
                    Device::Tv => ("TV not confirmed", "Check TV power and connection."),
                    Device::Audio => (
                        "Sound not confirmed",
                        "Check the active source and receiver signal.",
                    ),
                    Device::Receiver | Device::Input => {
                        ("Receiver not confirmed", "Check receiver power and input.")
                    }
                    Device::None => (
                        "Scene timed out",
                        "Check equipment status before trying again.",
                    ),
                },
            },
        }
    }

    fn write(&self, cfg: &Config, now: u64) -> Json {
        let label = |c| device(c, cfg.switches());
        let (reason, next) = self.message(cfg);
        let mut result = json!({
            "run":self.run, "slot":self.slot, "label":cfg.targets[self.slot].label,
            "state":self.state(), "reason":reason, "next":next,
            "ageSeconds":now.saturating_sub(self.at)/1000,
            "matched":self.checks.names.iter().copied().map(label).collect::<Vec<_>>(),
            "matchedCount":self.checks.count,
            "skipped":self.checks.skipped.labels(cfg, self.slot),
            "skippedCount":self.checks.skipped.count,
        });
        if self.end == End::Confirmed && cfg.targets[self.slot].playback == Scene::Shield {
            result.set("shieldAtFinish", power(self.checks.shield));
        }
        if self.stopped != Command::None {
            result.set("step", label(self.stopped));
        }
        if let Some(cmd) = self.checks.unresolved {
            result.set("unconfirmed", label(cmd));
        }
        result
    }
}

#[derive(Default)]
pub(super) struct Journal {
    current: Checks,
    last: Option<ResultCard>,
    previous: Option<ResultCard>,
}

impl Journal {
    pub(super) fn polled(
        &mut self,
        h: &Host,
        r: &avr_control::Reading<'_>,
        sources: Sources,
        shield: Power,
        now: u64,
    ) {
        let step = h.status();
        let checked = &mut self.current;
        checked.sources = sources;
        checked.shield = shield;
        if let Some((stage, goal)) = h.worker.skipped_outlet() {
            checked.skipped.skip_switch(stage, goal);
        }
        if step.phase == Phase::Send {
            checked.unresolved = Some(step.command);
        } else if h.progress().status == Status::Confirmed || (h.pending() && !h.worker.verifying())
        {
            checked.unresolved = None;
        }
        if h.codec_skipped {
            checked.skipped.skip_sound(Command::Observe(Device::Audio));
        }
        checked.read(h, r, now);
    }

    pub(super) fn received(&mut self, receipt: Receipt) {
        if matches!(
            receipt,
            Receipt::Refused | Receipt::NotSent | Receipt::Unchanged | Receipt::Interlock(_)
        ) {
            self.current.unresolved = None;
        }
    }

    pub(super) fn end(
        &mut self,
        p: Progress,
        stopped: Command,
        audio: AudioTargets,
        end: End,
        now: u64,
    ) {
        let Some(slot) = p.selection.row.checked_sub(1) else {
            return;
        };
        self.previous = self.last.take();
        self.last = Some(ResultCard {
            run: p.run,
            slot: slot as usize,
            at: now,
            end,
            reason: p.reason,
            stopped,
            checks: std::mem::take(&mut self.current),
            audio,
        });
    }
}

impl Scenes {
    /// Only the most recent completed selection can be compared to the
    /// room. A later run must not be described as an external change.
    pub fn results(&self, now: u64) -> Json {
        let mut cards = Vec::new();
        if let Some(last) = &self.journal.last {
            let mut card = last.write(&self.host.cfg, now);
            if last.end == End::Confirmed && last.checks.count > 0 && !self.pending() {
                let (state, text) = last.compare(&self.host.cfg, &self.live, now);
                card["comparison"] = json!({"state":state,"detail":text});
            }
            cards.push(card);
        }
        if let Some(other) = &self.journal.previous {
            cards.push(other.write(&self.host.cfg, now));
        }
        Json::Array(cards)
    }

    pub(super) fn skip_notice(&self, run: u64) -> Option<&'static str> {
        let card = self.journal.last.as_ref()?;
        (card.run == run && card.end == End::Confirmed && card.checks.skipped.count > 0)
            .then(|| card.message(&self.host.cfg).0)
    }

    pub(super) fn last_result(&self, slot: usize) -> Option<Row> {
        let card = self.journal.last.as_ref().filter(|c| c.slot == slot)?;
        let name = card
            .checks
            .unresolved
            .map(|_| "Result unknown")
            .unwrap_or_else(|| card.message(&self.host.cfg).0);
        Some(Row::new("Last attempt", name, false))
    }
}

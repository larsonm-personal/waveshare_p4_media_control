//! Explain differences using only reads begun after the result. A new
//! session, an old sample and an absent reading are separate outcomes.
use super::*;
use crate::live::scenes::review::Feed;
use puck_policy::scene::Sample;

struct Later {
    at: u64,
    now: u64,
    stale: bool,
    missing: bool,
    waiting: bool,
}

impl Later {
    fn fresh(&mut self, time: Sample) -> bool {
        if time.started.is_none() {
            self.missing = true;
        } else if !time.fresh(self.now, MAX_AGE) {
            self.stale = true;
        } else if time.started.is_some_and(|start| start <= self.at) {
            self.waiting = true;
        } else {
            return true;
        }
        false
    }

    fn power(&mut self, name: &str, goal: Power, reading: &Reading<Power>) -> Option<String> {
        if goal == Power::Unknown || !self.fresh(reading.time) {
            return None;
        }
        let actual = reading.at(self.now);
        if actual == Power::Unknown {
            self.missing = true;
            return None;
        }
        (actual != goal)
            .then(|| format!("{name} is now {}. Expected {}.", power(actual), power(goal)))
    }
}

impl ResultCard {
    pub(super) fn compare(&self, cfg: &Config, f: &Feed, now: u64) -> (&'static str, String) {
        if !f.watching {
            return ("paused", "Monitoring is paused.".into());
        }
        let target = &cfg.targets[self.slot];
        let old = self.checks.sources;
        let live = f.poll.sources;
        let outlets = !target.switches.before.is_empty()
            || !target.switches.after_route.is_empty()
            || (target.receiver == Power::Off && !cfg.plan.before_power_change.is_empty());
        if (old.receiver != live.receiver && target.receiver != Power::Unknown)
            || (old.tv != live.tv && target.tv != Power::Unknown)
            || (old.assistant != live.assistant && outlets)
        {
            return (
                "session",
                "Device connection changed. Preview again for current readings.".into(),
            );
        }
        let mut report = Later {
            at: self.at,
            now,
            stale: false,
            missing: false,
            waiting: false,
        };
        if let Some(detail) = self.difference(cfg, target, f, &mut report) {
            return ("changed", detail);
        }
        if report.stale {
            ("stale", "An earlier reading expired.".into())
        } else if report.missing {
            ("missing", "Some devices have no current reading.".into())
        } else if report.waiting {
            ("waiting", "Waiting for newer readings.".into())
        } else if self.checks.skipped.count != 0 {
            (
                "matches",
                "Verified steps still match. Skipped steps excluded.".into(),
            )
        } else {
            ("matches", "Latest readings still match.".into())
        }
    }

    fn difference(
        &self,
        cfg: &Config,
        t: &SceneTarget,
        f: &Feed,
        check: &mut Later,
    ) -> Option<String> {
        let s = &f.state;
        for (name, goal, reading) in [("Receiver", t.receiver, &s.receiver), ("TV", t.tv, &s.tv)] {
            if let Some(message) = check.power(name, goal, reading) {
                return Some(message);
            }
        }
        let now = check.now;
        if !t.input.is_empty() && check.fresh(s.input.time) {
            let actual = s.input.text(now);
            if actual.is_empty()
                || s.receiver.at(now) != Power::On
                || s.input.predates(s.receiver.since().max(s.tv.since()))
            {
                check.missing = true;
            } else if route_key(actual) != route_key(&t.input) {
                return Some(format!(
                    "Receiver input changed from {} to {}.",
                    public_route(&t.input),
                    public_route(actual)
                ));
            }
        }
        if !t.tv_input.is_empty() && check.fresh(s.tv_source.time) {
            let tv = s.active_tv_source(now);
            if tv.app || (!tv.input.is_empty() && tv.input != t.tv_input) {
                return Some(format!("{}. Expected {}.", tv.issue(), t.tv_input));
            }
            check.missing |= tv.input.is_empty();
        }
        let after = &t.switches.after_route;
        let guard = &cfg.plan.before_power_change;
        let guard = if t.receiver == Power::Off {
            &guard[..]
        } else {
            &[]
        };
        for (stage, tasks) in [
            (Stage::After, after.as_slice()),
            (Stage::Guard, guard),
            (Stage::Entry, t.switches.before.as_slice()),
        ] {
            for task in tasks {
                if stage == Stage::Entry && after.iter().chain(guard).any(|a| a.slot == task.slot) {
                    continue;
                }
                if self.checks.skipped.outlet(stage, task.slot) {
                    continue;
                }
                if let Some(message) = check.power(
                    &cfg.switches()[task.slot].label,
                    on(task.on),
                    s.outlet(task.slot),
                ) {
                    return Some(message);
                }
            }
        }
        if !check.waiting && !check.missing && !check.stale {
            for (key, value) in self.audio.commands() {
                if self.checks.skipped.setting(key) {
                    continue;
                }
                if key != AudioSetting::Mode
                    && !check.fresh(Sample {
                        started: (f.poll.signal != 0).then_some(f.poll.signal),
                        stable: 0,
                    })
                {
                    continue;
                }
                match f.receiver.matches(value) {
                    Some(false) => {
                        return Some(format!(
                            "{} changed. Expected {}.",
                            key.label(),
                            audio_value(value)
                        ));
                    }
                    Some(true) => {}
                    None => check.missing = true,
                }
            }
        }
        None
    }
}

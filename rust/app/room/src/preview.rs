//! Public preview of one observed scene. Each row borrows its labels and
//! readings. Only explanations assembled at runtime need owned text.
use super::*;
use avr_control::{Command as Avr, owned::Reading as Receiver};
use puck_config::{Config, SceneTarget, roles::Target};
use puck_policy::scene::{Comparison, Links, Plan, Stage, World};

use std::borrow::Cow;

mod inspection;
pub use inspection::*;

#[derive(Debug, Clone)]
pub struct Goal<'a> {
    pub subject: Subject,
    pub phase: &'static str,
    pub property: &'a str,
    pub expected: &'a str,
    pub observed: &'a str,
    pub matches: Option<bool>,
    pub note: Cow<'static, str>,
}

impl<'a> Goal<'a> {
    fn power(
        subject: Subject,
        phase: &'static str,
        name: &'a str,
        goal: Power,
        r: &Reading<Power>,
        now: u64,
    ) -> Self {
        let actual = r.at(now);
        let note = if actual != Power::Unknown {
            ""
        } else if r.expired(now) {
            "stale"
        } else {
            "no reading"
        };
        Self {
            subject,
            phase,
            property: name,
            expected: power(goal),
            observed: power(actual),
            matches: (actual != Power::Unknown).then_some(actual == goal),
            note: note.into(),
        }
    }

    fn audio(setting: AudioSetting, value: Avr, receiver: &'a Receiver, current: bool) -> Self {
        let matched = if current {
            receiver.matches(value)
        } else {
            None
        };
        let property = if matches!(value, Avr::Compression(_)) {
            "receiver.compression"
        } else {
            setting.label()
        };
        let note = if !current {
            "read after routing"
        } else if matched.is_none() {
            "unavailable on this signal"
        } else {
            ""
        };
        Self {
            subject: Subject::Setting(setting),
            phase: "audio",
            property,
            expected: audio_value(value),
            observed: if matched.is_some() {
                audio_reading(value, receiver)
            } else {
                "unknown"
            },
            matches: matched,
            note: note.into(),
        }
    }
}

impl<'a> Snapshot<'a> {
    fn switch_goals(&self, rows: &mut Vec<Goal<'a>>, stage: Stage, list: &[Target]) {
        let phase = match stage {
            Stage::Entry => "before",
            Stage::Guard => "power guard",
            Stage::After => "after_route",
        };
        for task in list {
            let mut row = Goal::power(
                Subject::Switch(stage, *task),
                phase,
                &self.cfg.switches()[task.slot].id,
                on(task.on),
                self.state.outlet(task.slot),
                self.now,
            );
            if !task.required {
                if row.note.is_empty() {
                    row.note = "optional".into();
                } else {
                    row.note.to_mut().push_str(", optional");
                }
            }
            rows.push(row);
        }
    }

    fn receiver_input(&self, compared: &Comparison) -> Goal<'a> {
        let s = self.state;
        let now = self.now;
        let input = if compared.input_current {
            s.input.text(now)
        } else {
            ""
        };
        let note = if !input.is_empty() {
            ""
        } else if s.input.expired(now) {
            "stale"
        } else {
            "no active input"
        };
        Goal {
            phase: "route",
            subject: Subject::Input,
            property: "receiver.input",
            expected: public_route(&self.target.input),
            observed: public_route(input),
            matches: (!input.is_empty()).then_some(compared.input_matches),
            note: note.into(),
        }
    }

    fn television_input(&self, compared: &Comparison) -> Goal<'a> {
        let s = self.state;
        let now = self.now;
        let tv = s.active_tv_source(now);
        let observed = if tv.app {
            "TV app"
        } else if tv.input.is_empty() {
            "unknown"
        } else {
            &tv.input
        };
        let matched = (tv.app || !tv.input.is_empty()).then_some(compared.port_matches);
        let note = if matched == Some(true) {
            Cow::Borrowed("")
        } else {
            Cow::Owned(format!(
                "{}, wait only",
                if s.tv_source.expired(now) {
                    "stale"
                } else {
                    tv.issue()
                }
            ))
        };
        Goal {
            phase: "route",
            subject: Subject::Port,
            property: "tv.input",
            expected: &self.target.tv_input,
            observed,
            matches: matched,
            note,
        }
    }

    fn audio_goals(&self, rows: &mut Vec<Goal<'a>>, receiver: &'a Receiver, compared: &Comparison) {
        let t = self.target;
        let mut audio = t.audio;
        if let Some(rule) = &t.codec {
            let choice = CodecChoice::new(rule, compared.branch, self.state.codec.text(self.now));
            let note = if choice.matches.is_some() {
                choice.describe()
            } else {
                format!("wait for fresh codec, then {}", choice.describe())
            };
            rows.push(Goal {
                phase: "after_route",
                subject: Subject::Codec,
                property: "signal.codec",
                expected: &rule.equals,
                observed: if choice.observed.is_empty() {
                    "unknown"
                } else {
                    choice.observed
                },
                matches: choice.matches,
                note: Cow::Owned(note),
            });
            choice.apply(&mut audio);
        }
        for (setting, value) in audio.commands() {
            rows.push(Goal::audio(
                setting,
                value,
                receiver,
                compared.audio_current,
            ));
        }
    }
}

pub fn preview<'a>(
    cfg: &'a Config,
    target: &'a SceneTarget,
    state: &'a State,
    receiver: &'a Receiver,
    now: u64,
) -> Vec<Goal<'a>> {
    let snapshot = Snapshot {
        cfg,
        target,
        state,
        now,
    };
    let plan = snapshot.plan(cfg.linked_tv).expect("validated timing");
    snapshot.goals(plan, receiver, snapshot.compare(receiver))
}

impl<'a> Snapshot<'a> {
    fn goals(&self, plan: Plan, receiver: &'a Receiver, compared: Comparison) -> Vec<Goal<'a>> {
        let t = self.target;
        let path = plan.power_path(&self.seen());
        let mut rows = Vec::new();
        self.switch_goals(&mut rows, Stage::Entry, &t.switches.before);
        if compared.guard {
            self.switch_goals(&mut rows, Stage::Guard, &self.cfg.plan.before_power_change);
        }
        let mut devices = [
            (
                Subject::Receiver,
                "receiver.power",
                t.receiver,
                &self.state.receiver,
            ),
            (Subject::Tv, "tv.power", t.tv, &self.state.tv),
        ];
        if !path.receiver_first && path.change_tv {
            devices.reverse();
        }
        for (subject, name, expected, reading) in devices {
            if expected == Power::Unknown {
                continue;
            }
            let mut goal = Goal::power(subject, "route", name, expected, reading, self.now);
            if subject == Subject::Receiver && path.receiver != reading.at(self.now) {
                goal.matches = None;
                goal.observed = "unknown";
                goal.note = "read again after TV change".into();
            }
            rows.push(goal);
        }
        if plan.check_input {
            rows.push(self.receiver_input(&compared));
        }
        if plan.check_port {
            rows.push(self.television_input(&compared));
        }
        self.switch_goals(&mut rows, Stage::After, &t.switches.after_route);
        self.audio_goals(&mut rows, receiver, &compared);
        rows
    }
}

//! Read-only inspection of an installed target. The controller supplies
//! timestamps, capabilities and bindings from the same sources as a poll.
use super::*;
use puck_policy::scene::{Choice, Inspection, compare};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Subject {
    Receiver,
    Tv,
    Input,
    Port,
    Switch(Stage, Target),
    Codec,
    Setting(AudioSetting),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Need {
    Match,
    Change,
    Read,
    Wait,
    Condition,
    Unlinked,
    Unavailable,
    Skip,
}

#[derive(Debug)]
pub struct Step<'a> {
    pub goal: Goal<'a>,
    pub name: &'a str,
    pub group: &'a str,
    pub need: Need,
    pub optional: bool,
    pub delay_ms: u64,
}

impl<'a> Step<'a> {
    fn from_goal(goal: Goal<'a>, cfg: &'a Config, links: Links<'_>, audio_current: bool) -> Self {
        use Subject::*;
        let mut step = Self {
            name: match goal.subject {
                Receiver => "Receiver power",
                Tv => "TV power",
                Input => "Receiver input",
                Port => "TV input",
                Switch(_, t) => &cfg.switches()[t.slot].label,
                Codec => "Codec",
                Setting(setting) => setting.label(),
            },
            group: "",
            need: match goal.matches {
                Some(true) => Need::Match,
                Some(false) => Need::Change,
                None => Need::Read,
            },
            optional: false,
            delay_ms: 0,
            goal,
        };
        match step.goal.subject {
            Switch(_, t) => {
                step.group = cfg.plan.groups.get(t.group).map_or("", |g| &g.label);
                step.optional = !t.required;
                step.delay_ms = t.receiver_on_ms.into();
                if links.switches.get(t.slot) != Some(&1) {
                    step.need = Need::Unlinked;
                }
            }
            Tv | Port if !links.television => step.need = Need::Unlinked,
            Tv if !links.tv_power && step.need == Need::Change => {
                step.need = Need::Unavailable;
                step.goal.note = "set power on the TV".into();
            }
            Port if step.need != Need::Match => step.need = Need::Wait,
            Receiver | Input | Codec | Setting(_) if !links.receiver => step.need = Need::Unlinked,
            Codec => step.need = Need::Condition,
            Setting(_) if audio_current && step.goal.matches.is_none() => {
                step.need = Need::Skip;
                step.optional = true;
            }
            _ => {}
        }
        step
    }
}

/// Choosing the currently pending scene is a no-op. A different target
/// replaces the selection but cannot bypass an outstanding observation.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SelectionEffect {
    Start,
    AlreadyPending,
    Replace,
}

#[derive(Debug)]
pub struct Outline<'a> {
    pub target: &'a SceneTarget,
    pub steps: Vec<Step<'a>>,
    pub selection: SelectionEffect,
    pub first: Inspection,
    pub linked_change: bool,
    pub quiet_ms: u64,
    pub conditional_guard: bool,
}

impl Host {
    /// Index zero denotes All off. No grants, stream operations, or changes
    /// to the active scene, retry budgets, log, or observation times.
    pub fn inspect<'a>(
        &'a self,
        index: usize,
        state: &'a State,
        receiver: &'a Receiver,
        links: Links<'_>,
        now: u64,
    ) -> Option<Outline<'a>> {
        let target = self.cfg.targets.get(index)?;
        let world = Snapshot {
            cfg: &self.cfg,
            target,
            state,
            now,
        };
        let plan = world.plan(self.linked)?;
        let mut choices = [Choice::default(); 7];
        let audio = world.facts(&receiver.view(), &mut choices);
        let seen = world.seen();
        let path = plan.power_path(&seen);
        let compared = compare(plan, &seen, &audio, now);
        let selection = if !self.pending() {
            SelectionEffect::Start
        } else if self.progress().selection.row as usize == index + 1 {
            SelectionEffect::AlreadyPending
        } else {
            SelectionEffect::Replace
        };
        let first = if selection == SelectionEffect::AlreadyPending {
            Inspection {
                next: self.status(),
                reason: self.progress().reason,
                prior: false,
            }
        } else {
            self.worker.inspect(plan, &world, now, &audio, links)
        };
        let steps = world
            .goals(plan, receiver, compared)
            .into_iter()
            // A required entry that already turns a guarded outlet off is
            // checked again before power. Present it once, not as two writes.
            .filter(|g| !matches!(g.subject, Subject::Switch(Stage::Guard, guard)
                if target.switches.before.iter().any(|t| t.slot == guard.slot && !t.on && t.required)))
            .map(|goal| Step::from_goal(goal, &self.cfg, links, compared.audio_current))
            .collect();
        let quiet_ms = if (path.change_receiver || path.linked_change)
            && path.receiver != Power::Off
            && !self.cfg.plan.before_power_change.is_empty()
        {
            plan.lead
        } else {
            0
        };
        Some(Outline {
            target,
            steps,
            selection,
            first,
            linked_change: path.linked_change,
            conditional_guard: path.guard
                && plan.receiver != Power::Off
                && !(path.change_receiver && path.receiver != Power::Unknown)
                && !(path.linked_change && seen.tv.value != Power::Unknown),
            quiet_ms,
        })
    }
}

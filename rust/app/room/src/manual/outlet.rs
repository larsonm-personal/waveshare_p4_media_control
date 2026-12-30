//! A manual press has one required task and no receiver or TV route.
//! Keep the scene worker in charge of retry deadlines and pending writes.
use super::{ButtonLabel, Command, Config, Decision, Log, Phase, State, on};
use crate::observed::valid_tasks;
use puck_policy::scene::{
    AudioFacts, Limits, Observed, OutletCommand, Plan, Readings, Sequence, Stage, Task, World,
};
use std::sync::Arc;

struct Outlet {
    target: OutletCommand,
    observed: Observed,
}

impl World for Outlet {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        (stage == Stage::Entry)
            .then_some(Task {
                outlet: self.target,
                settle: 0,
            })
            .into_iter()
    }

    fn outlet(&self, slot: u8) -> Observed {
        if slot == self.target.slot {
            self.observed
        } else {
            Observed::default()
        }
    }

    fn seen(&self) -> Readings<'_> {
        Readings::default()
    }
}

pub struct AccessoryGoal {
    cfg: Arc<Config>,
    goal: Option<Outlet>,
    worker: Box<Sequence>,
    written: bool,
    attempt: u32,
}

impl AccessoryGoal {
    pub(super) fn new(cfg: Arc<Config>) -> Self {
        Self {
            worker: Box::new(Sequence::for_outlets(cfg.switches().len())),
            cfg,
            goal: None,
            written: false,
            attempt: 0,
        }
    }

    pub fn pending(&self) -> bool {
        self.goal.is_some()
    }

    pub fn role(&self) -> &str {
        let Some(goal) = &self.goal else { return "" };
        &self.cfg.switches()[usize::from(goal.target.slot)].id
    }

    pub fn press(&mut self, role: &str, enable: bool, slot: usize, now: u64) -> bool {
        if self.cfg.switches().get(slot).is_none_or(|s| s.id != role)
            || !valid_tasks(Stage::Guard, &self.cfg.plan.before_power_change)
        {
            return false;
        }
        let Ok(slot) = u8::try_from(slot) else {
            return false;
        };
        let Some(limits) = Limits::new(self.cfg.timeout, self.cfg.max_attempts) else {
            return false;
        };
        let target = OutletCommand::new(slot, enable);
        if self.goal.as_ref().is_some_and(|g| g.target == target) {
            return false;
        }
        let plan = Plan {
            receiver: super::Power::Unknown,
            tv: super::Power::Unknown,
            check_input: false,
            check_port: false,
            linked: false,
            lead: 0,
            settings: 0,
            limits,
        };
        let goal = Outlet {
            target,
            observed: Observed::default(),
        };
        self.worker.start(plan, &goal, now);
        self.goal = Some(goal);
        self.written = false;
        self.attempt = 0;
        true
    }

    pub fn matches(&self, seen: &State, now: u64) -> bool {
        self.goal.as_ref().is_some_and(|goal| {
            seen.outlet(usize::from(goal.target.slot)).at(now) == on(goal.target.on)
        })
    }

    fn label<'a>(cfg: &'a Config, goal: &Outlet) -> ButtonLabel<'a> {
        let role = &cfg.switches()[usize::from(goal.target.slot)].id;
        ButtonLabel::Outlet(role, on(goal.target.on))
    }

    pub fn poll(&mut self, seen: &State, now: u64, waiting: Command, log: &mut Log) -> Decision {
        let Some(goal) = &mut self.goal else {
            return Decision::default();
        };
        goal.observed = seen.outlet(usize::from(goal.target.slot)).observed(now);
        let (step, _) = self.worker.poll(goal, now, waiting, &AudioFacts::default());
        self.attempt = step.attempt;
        match step.phase {
            Phase::Ready => {
                let status = if self.written {
                    "confirmed"
                } else {
                    "already set"
                };
                log.line(now, format!("{} {status}", Self::label(&self.cfg, goal)));
                self.goal = None;
            }
            Phase::Failed => self.cancel(now, log, "Timed out"),
            _ => {}
        }
        step
    }

    pub fn sent(&mut self, now: u64, log: &mut Log, channel: &str, lost: bool) {
        let Some(goal) = &self.goal else { return };
        self.written = true;
        let delivery = super::ButtonDelivery {
            attempt: self.attempt,
            limit: self.cfg.max_attempts,
            channel,
            lost,
            check: None,
        };
        delivery.record(now, log, Self::label(&self.cfg, goal));
    }

    pub fn cancel(&mut self, now: u64, log: &mut Log, reason: &str) {
        if let Some(goal) = self.goal.take() {
            log.line(
                now,
                format!("{} stopped. {reason}", Self::label(&self.cfg, &goal)),
            );
            self.worker.cancel();
        }
    }
}

//! Read-only scene preview for the panel and HTTPS. A live observation
//! can be newer than the last scene poll. Keep the two clocks separate.
use super::*;
use crate::prelude::*;
use puck_dial::model::Row;

#[derive(Default)]
pub(super) struct Feed {
    pub(super) state: State,
    pub(super) receiver: Arc<Receiver>,
    pub(super) poll: ScenePoll,
    pub(super) watching: bool,
}

impl Scenes {
    /// Called by the existing observation loop. Neither opening a preview
    /// nor leaving it open asks the workers to refresh.
    pub fn track(
        &mut self,
        sample: ScenePoll,
        readings: Readings<'_>,
        outlets: &State,
        watching: bool,
        now: u64,
    ) {
        let f = &mut self.live;
        f.watching = watching;
        let s = &mut f.state;
        let old = f.poll.sources;
        if old.receiver != sample.sources.receiver {
            s.receiver = Default::default();
            s.input = Default::default();
            s.codec = Default::default();
        }
        if old.tv != sample.sources.tv {
            s.tv = Default::default();
            s.tv_source = Default::default();
        }
        if old.assistant != sample.sources.assistant {
            s.switches.clear();
        }
        if !watching {
            *s = State::default();
        }
        if let Some(r) = readings.receiver.filter(|_| watching) {
            let mut view = r.view();
            sample.receiver(s, &mut view, now);
            f.receiver = if r.signal.is_some() && view.signal.is_none() {
                Arc::new(Receiver {
                    zone: r.zone.clone(),
                    signal: None,
                })
            } else {
                r.clone()
            };
        } else {
            s.receiver = Default::default();
            s.codec = Default::default();
            s.input = Default::default();
            if readings.receiver_stale && sample.denon != 0 && watching {
                s.receiver.time.started = Some(sample.denon);
                s.input.time.started = Some(sample.denon);
            }
            if f.receiver.signal.is_some() || !f.receiver.zone.input.is_empty() {
                f.receiver = Arc::default();
            }
        }
        if watching {
            sample.devices(s, readings.tv, outlets, self.host.cfg.switches().len(), now);
            if sample.tv != 0 && now.saturating_sub(sample.tv) >= MAX_AGE {
                s.tv.time.started = Some(sample.tv);
                s.tv_source.time.started = Some(sample.tv);
            }
        }
        f.poll = sample;
    }

    fn review(&self, slot: usize, now: u64) -> Option<Outline<'_>> {
        let f = &self.live;
        self.host
            .inspect(slot, &f.state, &f.receiver, f.poll.links(), now)
    }

    pub fn catalog(&self) -> Json {
        Json::Array(
            self.host
                .cfg
                .targets
                .iter()
                .enumerate()
                .map(|(slot, t)| json!({"slot":slot,"label": if slot == 0 { "All off" } else { &t.label },"id":t.id}))
                .collect(),
        )
    }

    fn headline(&self, review: &Outline<'_>) -> (&'static str, String) {
        let first = review.first;
        let next = first.next;
        let name = device(next.command, self.host.cfg.switches());
        if !self.live.watching {
            return ("Monitoring paused", "Resume in Webmin".into());
        }
        if review.selection == SelectionEffect::AlreadyPending {
            return ("Already running", "Repeating does not restart".into());
        }
        match first.reason {
            Reason::Unlinked => return ("Link needed", name.into()),
            Reason::Unavailable => return ("Set power on TV", "No TV power control".into()),
            Reason::Disconnected => return ("Disconnected", "Check Wi-Fi".into()),
            _ => {}
        }
        if first.prior {
            return ("Wait for earlier command", format!("Read {name} again"));
        }
        match next.phase {
            Phase::Ready => ("No changes needed", "Check again when started".into()),
            Phase::Lead => ("Hold power", "Confirm outlets off".into()),
            Phase::Settling => ("Wait for receiver", "Check again after warmup".into()),
            Phase::Send => (
                "First change",
                request(next.command, review.target, self.host.cfg.switches()).to_string(),
            ),
            Phase::Missing if next.command.device() == Device::TvInput => {
                ("Waiting for TV input", review.target.tv_input.clone())
            }
            Phase::Failed => ("Cannot continue", name.into()),
            _ => ("Check first", name.into()),
        }
    }

    pub fn preview(&self, slot: usize, now: u64) -> Option<Json> {
        let plan = self.review(slot, now)?;
        let (title, detail) = self.headline(&plan);
        let target = plan.target;
        let power = |p| match p {
            Power::On => "on",
            Power::Off => "off",
            Power::Unknown => "leave unchanged",
        };
        // Use public health-list positions. Labels need not be unique and
        // private switch assignments never belong in a preview.
        let mut switches = Vec::new();
        for (stage, tasks) in [
            ("before", &target.switches.before),
            ("after routing", &target.switches.after_route),
        ] {
            for task in tasks {
                switches.push(json!({"slot":task.slot, "stage":stage,
                    "on":task.on, "required":task.required}));
            }
        }
        let route = json!({"receiver":power(target.receiver), "input":target.input,
            "tv":power(target.tv), "tvInput":target.tv_input,
            "player":target.playback.playback(), "switches":switches});
        let mut steps = Vec::with_capacity(plan.steps.len());
        for step in &plan.steps {
            let goal = &step.goal;
            let mut row = json!({"name":step.name, "need":need(step.need), "stage":goal.phase,
                "target":goal.expected, "seen":goal.observed});
            if !goal.note.is_empty() {
                row.set("note", goal.note.as_ref());
            }
            if step.optional {
                row.set("optional", true);
            }
            if !step.group.is_empty() {
                row.set("group", step.group);
            }
            if step.delay_ms > 0 {
                row.set("settleMs", step.delay_ms);
            }
            steps.push(row);
        }
        Some(
            json!({"slot":slot, "id":plan.target.id,"label":if slot==0 { "All off" } else { &plan.target.label },
            "route":route, "conditionalGuard":plan.conditional_guard,
            "title":title,"detail":detail,"steps":steps,"quietMs":plan.quiet_ms,
            "replaces":plan.selection==SelectionEffect::Replace, "linked":plan.linked_change}),
        )
    }

    pub(in crate::live) fn review_rows(&self, slot: usize, now: u64) -> Vec<Row> {
        let Some(plan) = self.review(slot, now) else {
            return vec![Row::new("Scene changed", "Go back and choose again", false)];
        };
        let (title, detail) = self.headline(&plan);
        let mut rows = vec![Row::new(title, detail, false)];
        if let Some(info) = self.last_result(slot) {
            rows.push(info);
        }
        if plan.selection == SelectionEffect::Replace {
            rows.push(Row::new("If started", "Replaces current scene", false));
        }
        if plan.linked_change {
            rows.push(Row::new("Linked power", "Recheck receiver after TV", false));
        }
        if plan.quiet_ms > 0 {
            rows.push(Row::new(
                if plan.conditional_guard {
                    "If power must change"
                } else {
                    "Before power change"
                },
                format!("Keep outlets off {} ms", plan.quiet_ms),
                false,
            ));
        }
        for step in &plan.steps {
            let goal = &step.goal;
            let status = need(step.need);
            let prefix = if plan.conditional_guard
                && matches!(
                    goal.subject,
                    Subject::Switch(puck_policy::scene::Stage::Guard, _)
                ) {
                "If needed | "
            } else if step.optional {
                "Optional "
            } else {
                ""
            };
            let note = if step.need == Need::Match {
                format!("{prefix}{status} | {}", goal.expected)
            } else if step.need == Need::Condition {
                format!("If {} | check again", goal.expected)
            } else if goal.observed != "unknown" && step.need == Need::Change {
                format!("{prefix}{} -> {}", goal.observed, goal.expected)
            } else {
                format!("{prefix}{status} | {}", goal.expected)
            };
            rows.push(Row::new(step.name, note, false));
            if step.delay_ms > 0 && step.need != Need::Match {
                rows.push(Row::new(
                    "Receiver on first",
                    format!("At least {} ms", step.delay_ms),
                    false,
                ));
            }
        }
        rows
    }
}

fn need(value: Need) -> &'static str {
    match value {
        Need::Match => "Matches",
        Need::Change => "Change",
        Need::Read => "Check",
        Need::Wait => "Wait",
        Need::Condition => "If",
        Need::Unlinked => "Link needed",
        Need::Unavailable => "Unavailable",
        Need::Skip => "Skip",
    }
}

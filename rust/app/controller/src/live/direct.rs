//! Resolve the selected button against observed equipment state. The policy
//! owns retries and authorization. This adapter owns names, source data,
//! user feedback and the final command.
mod binding;
use super::{ButtonResults, Effects, Order};
use binding::{Binding, Candidate};
use puck_config::Config;
use puck_dial::model::Face;
use puck_policy::direct::*;
use puck_room::{
    ButtonDelivery, ButtonState, Feedback, LightFeedback, Log, ReceiverSource, Selected,
};
use std::collections::BTreeSet;

pub struct ButtonUpdate<'a> {
    pub selected: Option<Selected>,
    pub state: &'a ButtonState<'a>,
    pub replies: &'a ButtonResults,
    pub now: u64,
    pub reserved: bool,
}

pub struct EquipmentControl {
    pub control: Direct,
    pub linked: BTreeSet<String>,
    pub assistant: u64,
    pub generation: u64,
    pub signal_at: Option<u64>,
    active: Option<Binding>,
    lighting: LightFeedback,
    compression_notice: String,
    pub status: Report,
    timeout: u64,
    limit: u32,
}
impl Default for EquipmentControl {
    fn default() -> Self {
        Self {
            control: Direct::default(),
            linked: Default::default(),
            assistant: 1,
            generation: 1,
            signal_at: None,
            active: Default::default(),
            lighting: LightFeedback::default(),
            compression_notice: String::new(),
            status: Report::default(),
            timeout: 4000,
            limit: 3,
        }
    }
}
impl EquipmentControl {
    pub fn configure(&mut self, cfg: &Config, now: u64) {
        self.timeout = cfg.timeout;
        self.limit = cfg.max_attempts;
        self.status = self.control.turn(
            now,
            Turn {
                trigger: Trigger::Reset,
                ..Default::default()
            },
        );
        self.active = None;
        self.linked.clear();
        self.lighting = LightFeedback::default();
    }
    pub fn busy(&self) -> bool {
        self.status.operation != 0
    }
    pub fn feedback(&self) -> Feedback<'_> {
        let notice = if self.status.lighting {
            self.lighting.notice()
        } else if self.status.notice > 0 {
            self.compression_notice.as_str()
        } else {
            ""
        };
        Feedback {
            links: &self.linked,
            sending: self.status.light != 0,
            notice,
        }
    }
    pub fn show(&self, f: &Face, delay: &mut u64) {
        if f.on_ring() && (self.status.lighting || (*delay == 0 && self.status.notice != 0)) {
            *delay = self.status.notice;
        }
    }

    pub fn cancel(&mut self, now: u64, log: &mut Log) {
        self.status = self.control.turn(
            now,
            Turn {
                trigger: Trigger::Cancel,
                ..Default::default()
            },
        );
        if let Some(active) = self.active.take()
            && self.status.outcome == Outcome::Cancelled
        {
            active.stopped(now, log, "Scene selected");
        }
    }

    fn finish(&mut self, outcome: Outcome, now: u64, log: &mut Log, blocked: &str) {
        let Some(active) = &self.active else { return };
        match outcome {
            Outcome::Timeout if !active.receiver() => active.stopped(now, log, "Timed out"),
            Outcome::Already | Outcome::Confirmed | Outcome::Timeout => {
                let result = match outcome {
                    Outcome::Already => "already set",
                    Outcome::Confirmed => "confirmed",
                    _ => "timed out",
                };
                if let Binding::Receiver { level, .. } = active {
                    self.compression_notice = format!("DRC {} {result}", level.label());
                }
                log.line(now, format!("{} {result}", active.label()));
            }
            Outcome::Blocked => active.stopped(now, log, blocked),
            Outcome::Refused => active.stopped(
                now,
                log,
                if active.receiver() {
                    "Receiver changed or unavailable"
                } else {
                    "Check the link and state"
                },
            ),
            Outcome::Changed | Outcome::Unavailable => active.stopped(
                now,
                log,
                if active.receiver() {
                    "Source changed or unavailable"
                } else {
                    "Unavailable"
                },
            ),
            _ => return,
        }
        self.active = None;
    }
    fn sent(&self, now: u64, log: &mut Log, lost: bool, attempt: u32) {
        let Some(active) = &self.active else { return };
        let receiver = active.receiver();
        let delivery = ButtonDelivery {
            attempt,
            limit: self.limit,
            channel: if receiver {
                "Denon HTTP"
            } else {
                "Home Assistant"
            },
            lost,
            check: receiver.then_some(self.timeout),
        };
        delivery.record(now, log, active.label());
    }

    fn request(&self, data: &ButtonResults, available: bool) -> Turn {
        Turn {
            timeout: self.timeout,
            limit: self.limit,
            assistant: self.assistant,
            trigger: if data.retry {
                Trigger::Retry
            } else {
                Trigger::Observe
            },
            available,
            direct: data.answer(),
            lighting: data.lighting,
            ..Default::default()
        }
    }

    pub fn update(&mut self, input: ButtonUpdate<'_>, out: &mut Effects, log: &mut Log) -> bool {
        let ButtonUpdate {
            selected,
            state,
            replies,
            now,
            reserved,
        } = input;
        if !self.busy() && self.status.light == 0 && self.status.notice == 0 && selected.is_none() {
            return false;
        }
        let mut request = self.request(
            replies,
            !reserved && out.action.is_none() && out.bluetooth.is_none(),
        );
        let mut blocked = "";
        if let Some(active) = &self.active
            && self.busy()
        {
            (request.current, blocked) = self.sample(active, state, now);
        }
        let candidate = Candidate::from(selected);
        request.choice = match &candidate {
            Candidate::None => Choice::None,
            Candidate::Lighting(_) => Choice::Light,
            Candidate::Button(binding) => {
                request.candidate = self.sample(binding, state, now).0;
                Choice::Button(binding.target())
            }
        };
        let attempt = self.status.attempt;
        let report = self.control.turn(now, request);
        self.status = report;

        // Finish the old identity before a replacement can take ownership.
        if let Some(result) = report.light_outcome {
            self.lighting.finish(result, now, log);
        }
        if let Some(answer @ (Answer::Sent | Answer::Uncertain)) = report.answer {
            self.sent(now, log, answer == Answer::Uncertain, attempt);
        }
        self.finish(report.previous, now, log, blocked);
        if report.replaced
            && let Some(active) = &self.active
        {
            active.stopped(now, log, "New target");
        }
        match candidate {
            Candidate::Button(mut binding) if report.selected => {
                if let Binding::Receiver { previous, .. } = &mut binding {
                    *previous = state.receiver.map(ReceiverSource::new);
                }
                self.active = Some(binding);
            }
            Candidate::Lighting(id) if report.effect == Effect::Activate => {
                self.lighting.start(id.clone(), now, log);
                out.action = Some(Order::Light(id));
            }
            _ => {}
        }
        self.finish(report.outcome, now, log, blocked);
        match (report.effect, &self.active) {
            (Effect::Check, Some(Binding::Outlet { role, .. })) => {
                out.action = Some(Order::Check(role.clone()))
            }
            (Effect::Write, Some(Binding::Outlet { role, on, .. })) => {
                out.action = Some(Order::Outlet(role.clone(), *on))
            }
            (Effect::Write, Some(Binding::Receiver { level, .. })) => {
                out.action = Some(Order::Compression(*level))
            }
            _ => {}
        }
        if report.wait.is_some() {
            out.check = report.wait;
        }
        report.satisfied
    }
}

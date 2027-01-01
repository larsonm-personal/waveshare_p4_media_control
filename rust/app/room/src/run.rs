//! Scene lifecycle and equipment receipts. Route projection and operator
//! messages read this state through separate modules.
mod report;
mod routes;
pub use report::{device, request, stale};

use super::*;
use avr_control::{Command as Avr, Reading as Receiver};
use puck_config::{Config, SceneTarget, roles::Switch};
use puck_dial::model::Scene;
use puck_policy::scene::{Branch, Choice, Evidence, Lifecycle, Links, Selection, World};
use std::sync::Arc;

/// No protocol objects or borrowed transport payloads live here. Accepted
/// writes survive a goal replacement in the transport that received them.
pub struct Host {
    pub cfg: Arc<Config>,
    pub revision: u32,
    pub linked: bool,
    pub roku_ir: bool,
    pub log: Log,
    pub worker: Box<Lifecycle>,
    pub seen: State,
    pub target: SceneTarget,
    pub branch: String,
    pub codec_skipped: bool,
    pub routes: Routes,
    pub routed: Scene,
    pub player: PlayerReport,
    pub evidence: Evidence,
    pub receiver_pending: bool,
    pub input_pending: bool,
    reconnected: u64,
}
impl Host {
    pub fn new(cfg: Arc<Config>, linked: bool) -> Self {
        Self {
            revision: 0,
            linked: linked || cfg.linked_tv,
            routes: cfg.routes(),
            worker: Box::new(Lifecycle::for_outlets(cfg.switches().len())),
            cfg,
            log: Log::default(),
            seen: State::default(),
            target: SceneTarget::default(),
            branch: String::new(),
            codec_skipped: false,
            routed: Scene::Off,
            player: PlayerReport::default(),
            evidence: Evidence::default(),
            roku_ir: false,
            receiver_pending: false,
            input_pending: false,
            reconnected: 0,
        }
    }
    pub fn progress(&self) -> Progress {
        self.worker.progress()
    }
    pub fn pending(&self) -> bool {
        self.worker.pending()
    }
    pub fn following(&self) -> bool {
        self.progress().status == Status::Following
    }
    pub fn shutting_down(&self) -> bool {
        self.progress().selection.shutdown
    }
    pub fn status(&self) -> Decision {
        self.worker.current()
    }
    pub fn connected(&self) -> bool {
        !self.progress().offline
    }
    pub fn can_reconfigure(&self) -> bool {
        self.connected() && !self.pending() && self.status().phase == Phase::Ready
    }
    pub fn set_connected(&mut self, online: bool, now: u64) {
        if self.connected() == online {
            return;
        }
        self.worker.connect(online);
        if online {
            self.reconnected = now;
            self.log.line(now, "Reconnected. Reading the room.");
            return;
        }
        self.log
            .line(now, "Disconnected. Cleared pending requests.");
        self.receiver_pending = false;
        self.input_pending = false;
        self.clear_target();
        self.seen = State::default();
        self.routed = Scene::Off;
        self.player = PlayerReport::default();
    }
    pub fn discard_earlier(&mut self) {
        if self.reconnected != 0 {
            self.seen.discard_before(self.reconnected);
        }
    }
    fn clear_target(&mut self) {
        self.target = SceneTarget::default();
        self.branch.clear();
    }
    pub fn select(&mut self, target: &SceneTarget, now: u64, mut row: u32) -> bool {
        if row == 0 {
            let old = self.progress().selection.row;
            row = if self.target.id == target.id && old != 0 {
                old
            } else if old == 1 {
                2
            } else {
                1
            };
        }
        self.start(target, now, row, false)
    }
    pub fn retry(&mut self, now: u64) -> bool {
        self.start(
            &self.target.clone(),
            now,
            self.progress().selection.row,
            true,
        )
    }
    fn start(&mut self, target: &SceneTarget, now: u64, row: u32, retry: bool) -> bool {
        let replacing = self.pending();
        let old = self.progress().run;
        let world = Snapshot {
            cfg: &self.cfg,
            target,
            state: &self.seen,
            now,
        };
        let Some(plan) = world.plan(self.linked) else {
            return false;
        };
        let key = Selection {
            row,
            revision: self.revision,
            shutdown: target.id == "off",
        };
        if self
            .worker
            .select(key, retry, plan, &world, now)
            .is_none_or(|next| next == old)
        {
            return false;
        }
        if !retry {
            self.target = target.clone();
            self.branch.clear();
        }
        self.evidence = Evidence::default();
        self.codec_skipped = false;
        self.routed = Scene::Off;
        let event = if retry {
            "Manual retry of "
        } else if replacing {
            "Replaced pending scene with "
        } else {
            "Selected "
        };
        self.log.line(now, format!("{event}{}", self.target.label));
        true
    }
    pub fn cancel(&mut self, now: u64) {
        if !self.pending() {
            return;
        }
        let prior = self.status();
        self.worker.cancel(now);
        self.log
            .line(now, format!("Cancelled {}", self.target.label));
        if prior.phase == Phase::Send {
            self.log.line(
                now,
                format!(
                    "{} may still take effect.",
                    request(prior.command, &self.target, self.cfg.switches())
                ),
            );
        }
        self.clear_target();
    }
    /// A display-only observation can revoke confirmation. It never replaces
    /// the timed evidence used to authorize a write.
    pub fn observe(&mut self, display: Option<&State>, now: u64) {
        if self.progress().status == Status::Confirmed {
            let seen = display.unwrap_or(&self.seen);
            let world = Snapshot {
                cfg: &self.cfg,
                target: &self.target,
                state: seen,
                now,
            };
            if let Some(plan) = world.plan(self.linked) {
                self.evidence = world
                    .seen()
                    .change_evidence(seen.tv_source.get(now).is_some_and(|tv| tv.app));
                self.worker.observe(plan, &world, now);
            }
        }
        if self.following() {
            self.clear_target();
        }
    }
    pub fn delivery(&mut self, event: Receipt, now: u64, ticket: u64) -> bool {
        if !self.worker.receipt(ticket, event, now) {
            return false;
        }
        if matches!(event, Receipt::Sent | Receipt::Uncertain) {
            let cmd = self.status().command;
            let channel = match cmd.device() {
                Device::Outlet => "Home Assistant",
                Device::Tv => "TV",
                _ => "Denon HTTP",
            };
            self.report(now, 0, channel);
            if event == Receipt::Uncertain {
                self.log.line(
                    now,
                    format!(
                        "{} reply missing. Checking state.",
                        device(cmd, self.cfg.switches())
                    ),
                );
            }
        }
        true
    }
    pub fn dispatched(&mut self, now: u64, channel: &str) {
        if self
            .worker
            .receipt(self.progress().ticket, Receipt::Sent, now)
        {
            self.report(now, 0, channel);
        }
    }
    pub fn advance(
        &mut self,
        r: &Receiver<'_>,
        waiting: Command,
        linked_change: bool,
        now: u64,
        links: Option<Links<'_>>,
    ) -> Option<Avr> {
        if linked_change {
            self.log.line(
                now,
                format!(
                    "Observed Denon {} via HDMI-CEC",
                    power(self.seen.receiver.at(now))
                ),
            );
        }
        if !self.pending() {
            return None;
        }
        let old = self.status();
        let world = Snapshot {
            cfg: &self.cfg,
            target: &self.target,
            state: &self.seen,
            now,
        };
        let mut choices = [Choice::default(); 7];
        let facts = world.facts(r, &mut choices);
        self.evidence = world
            .seen()
            .evidence(self.seen.tv_source.get(now).is_some_and(|tv| tv.app), now);
        let Some(branch) = self.worker.poll(&world, now, waiting, &facts, links) else {
            self.worker.disconnected();
            self.log.line(
                now,
                "Controller rejected invalid scene evidence. No request sent.",
            );
            return None;
        };
        if branch != Branch::None
            && let Some(rule) = self.target.codec.as_ref()
        {
            let choice = CodecChoice::new(rule, branch, self.seen.codec.text(now));
            let observed = if choice.observed.is_empty() {
                "unknown"
            } else {
                choice.observed
            };
            self.branch = format!(
                "Denon codec {observed} (expected {}) {}",
                rule.equals,
                choice.describe()
            );
            self.log.line(now, &self.branch);
            self.codec_skipped = branch == Branch::Skip;
            if branch != Branch::Fail {
                choice.apply(&mut self.target.audio);
                self.target.codec = None;
            }
        }
        let step = self.status();
        let changed = step.phase != old.phase
            || step.attempt != old.attempt
            || step.command.device() != old.command.device()
            || step.command.outlet().map(|o| o.slot) != old.command.outlet().map(|o| o.slot);
        if step.phase != Phase::Send
            && (!self.pending() || changed)
            && matches!(self.progress().reason, Reason::None | Reason::Timeout)
        {
            self.report(now, old.attempt, "");
        }
        if step.phase == Phase::Ready {
            for (setting, value) in self.target.audio.commands() {
                if r.matches(value).is_none() {
                    self.log.line(
                        now,
                        format!("Skipped Denon {} (unavailable)", setting.label()),
                    );
                }
            }
        }
        match (step.phase, step.command) {
            (Phase::Send, Command::Audio(setting)) => self.target.audio.command(setting),
            _ => None,
        }
    }
}

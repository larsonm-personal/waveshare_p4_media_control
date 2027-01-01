//! Panel status and immutable history. Transport workers never format a scene.
use super::Scenes;
use crate::prelude::*;
use puck_dial::model::{Face, Scene, View};
use puck_policy::scene::SourceNote;
use puck_room::*;

#[derive(Default, Clone, PartialEq, Eq)]
pub struct SceneDisplay {
    pub run: u64,
    pub check: u64,
    pub slot: u32,
    pub state: Status,
    pub id: String,
    pub label: String,
    pub detail: String,
    pub hint: String,
}
impl SceneDisplay {
    pub fn same_controls(&self, other: &Self) -> bool {
        self.run == other.run
            && self.slot == other.slot
            && self.state == other.state
            && self.id == other.id
            && self.label == other.label
            && self.detail == other.detail
            && self.hint == other.hint
    }
    pub fn write(&self, out: &mut Json) {
        if self.run == 0 {
            return;
        }
        let state = match self.state {
            Status::Following => "following",
            Status::Confirmed => "confirmed",
            Status::Blocked => "blocked",
            Status::Pending => "pending",
        };
        let mut scene =
            json!({"run":self.run,"slot":self.slot,"id":self.id,"label":self.label,"state":state});
        if self.state == Status::Pending {
            scene.set("check_ms", self.check);
            scene.set("step", self.detail.as_str());
        }
        if self.state == Status::Blocked {
            scene.set("reason", self.detail.as_str());
        }
        if !self.hint.is_empty() {
            scene.set("hint", self.hint.as_str());
        }
        out.set("scene", scene);
    }
}

fn subject(device: Device) -> Option<&'static str> {
    Some(match device {
        Device::Receiver => "denon",
        Device::Tv => "tv",
        Device::Input => "denon_input",
        Device::TvInput => "tv_input",
        Device::Outlet => "switch",
        Device::Audio => "denon_audio",
        Device::None => return None,
    })
}
fn note(value: SourceNote) -> Option<&'static str> {
    Some(match value {
        SourceNote::Unknown => "unknown",
        SourceNote::Matched => "match",
        SourceNote::Different => "different",
        SourceNote::App => "app",
        SourceNote::Omit => return None,
    })
}

#[derive(Clone)]
pub struct SceneChange {
    pub subject: &'static str,
    pub observed: &'static str,
    pub outlet: u32,
}
fn outlet_number(cmd: Command) -> u32 {
    cmd.outlet().map_or(0, |target| u32::from(target.slot) + 1)
}

impl SceneChange {
    pub(super) fn observed(h: &Host) -> Option<Self> {
        let p = h.progress();
        if p.reason == Reason::None {
            return None;
        }
        let cmd = h.status().command;
        let name = subject(cmd.device())?;
        let observed = match cmd.device() {
            Device::Input => note(h.evidence.input),
            Device::TvInput => note(h.evidence.port),
            _ => Some(power(p.observed)),
        }
        .unwrap_or("unknown");
        let outlet = outlet_number(cmd);
        Some(Self {
            subject: name,
            observed,
            outlet,
        })
    }
    pub fn write(&self) -> Json {
        let mut doc = json!({"subject":self.subject,"observed":self.observed});
        if self.outlet > 0 {
            doc.set("switch", self.outlet);
        }
        doc
    }
}
/// An immutable public history entry. JSON formatting can happen after releasing the panel.
pub struct SceneSample {
    receiver: Power,
    tv: Power,
    shield: Power,
    switches: Vec<Power>,
    input: Option<&'static str>,
    port: Option<&'static str>,
    subject: Option<&'static str>,
    pub(super) phase: &'static str,
    remaining: u64,
    attempt: u32,
    maximum: u32,
    goal: Power,
    outlet: u32,
    stale: bool,
    pub(super) signal_age: Option<u64>,
    pub(super) guarded: bool,
    pub(super) setting: &'static str,
}
impl SceneSample {
    pub(super) fn new(h: &Host, shield: Power, now: u64) -> Self {
        let seen = &h.seen;
        let step = h.status();
        let cmd = step.command;
        let phase = match step.phase {
            Phase::Ready => "ready",
            Phase::Send => "request",
            Phase::Confirming => "confirming",
            Phase::Missing => "missing",
            Phase::Settling => "settling",
            Phase::Lead => "lead",
            Phase::Finishing => "finishing",
            Phase::Skipped => "skipped",
            Phase::Failed => "failed",
        };
        Self {
            receiver: seen.receiver.at(now),
            tv: seen.tv.at(now),
            shield,
            switches: seen.switches.iter().map(|s| s.at(now)).collect(),
            input: note(h.evidence.input),
            port: note(h.evidence.port),
            subject: subject(cmd.device()),
            phase,
            remaining: step.remaining,
            attempt: step.attempt,
            maximum: h.cfg.max_attempts,
            goal: cmd.power(),
            outlet: outlet_number(cmd),
            stale: stale(step, seen, now),
            signal_age: None,
            guarded: false,
            setting: "",
        }
    }
    pub fn write(&self) -> Json {
        let mut doc = json!({"denon":power(self.receiver),"tv":power(self.tv),"shield":power(self.shield),
            "switches":self.switches.iter().map(|s|power(*s)).collect::<Vec<_>>(),"phase":self.phase});
        for (key, value) in [
            ("denon_input", self.input),
            ("tv_input", self.port),
            ("subject", self.subject),
        ] {
            if let Some(v) = value {
                doc.set(key, v);
            }
        }
        if self.remaining > 0 {
            doc.set("remaining_ms", self.remaining);
        }
        if self.attempt > 0 {
            doc.set("attempt", self.attempt);
            doc.set("max_attempts", self.maximum);
        }
        if self.goal != Power::Unknown {
            doc.set("goal", power(self.goal));
        }
        if self.outlet > 0 {
            doc.set("switch", self.outlet);
        }
        if self.stale {
            doc.set("stale", true);
        }
        if let Some(age) = self.signal_age {
            doc.set("signal_age_ms", age);
        }
        if self.guarded {
            doc.set("signal_guard", "expired or older than current input");
        }
        if !self.setting.is_empty() {
            doc.set("setting", self.setting);
        }
        doc
    }
}

impl Scenes {
    fn problem(&self, now: u64) -> &str {
        let h = &self.host;
        match h.progress().reason {
            Reason::Disconnected => "Room",
            Reason::Unavailable => "TV power",
            _ if h.status().command.device() == Device::TvInput => {
                h.seen.active_tv_source(now).issue()
            }
            _ => device(h.status().command, h.cfg.switches()),
        }
    }
    fn blocked(&self, now: u64) -> String {
        let suffix = match self.host.progress().reason {
            Reason::Unavailable => " unavailable",
            Reason::Unlinked => " not linked",
            Reason::Interlock => return format!("Check {}", self.problem(now)),
            Reason::NotSent => return "Not sent".into(),
            Reason::Refused => " refused",
            Reason::Disconnected => " disconnected",
            Reason::Guard => {
                if self.host.progress().observed == Power::On {
                    " is on"
                } else {
                    " unknown"
                }
            }
            _ if self.host.status().command.device() == Device::TvInput => " (timed out)",
            _ => " timed out",
        };
        format!("{}{suffix}", self.problem(now))
    }
    pub(super) fn blocked_line(&mut self, now: u64) {
        let text = format!("{} blocked. {}", self.host.target.label, self.blocked(now));
        self.host.log.line(now, text);
    }

    pub fn show(&self, f: &mut Face, now: u64, notice: &mut u64) -> SceneDisplay {
        let h = &self.host;
        let p = h.progress();
        let t = &h.target;
        let step = h.status();
        let display = p.display(step);
        f.scene_pending = h.pending();
        f.can_retry_off = display.retry_off;
        f.can_turn_off = !h.shutting_down();
        if self.row() == 0 {
            return SceneDisplay::default();
        }
        let mut out = SceneDisplay {
            run: p.run,
            slot: self.row() - 1,
            id: t.id.clone(),
            label: t.label.clone(),
            state: p.status,
            ..Default::default()
        };
        if p.status == Status::Confirmed {
            let skipped = self.skip_notice(p.run);
            if t.playback == Scene::Shield && f.active == Scene::Shield && self.shield != Power::On
            {
                let hint = if self.shield == Power::Off {
                    "Wake Shield"
                } else {
                    "Check Shield"
                };
                out.hint = match skipped {
                    Some(note) => format!("{hint}. {note}"),
                    None => hint.into(),
                };
                if f.view == View::Home && f.notice.is_empty() {
                    f.notice = hint.into();
                }
            } else if let Some(note) = skipped {
                out.hint = note.into();
                if f.view == View::Home && now < p.notice_until {
                    f.notice = note.into();
                    f.warning = true;
                    *notice = p.notice_until - now;
                }
            } else if f.view == View::Home && now < p.notice_until {
                f.notice = format!("{} ready", t.label);
                *notice = p.notice_until - now;
            }
            return out;
        }
        let name = device(step.command, h.cfg.switches());
        let pending = h.pending();
        if pending {
            out.check = p.wake.saturating_sub(now);
            out.detail = name.into();
        } else {
            out.detail = self.blocked(now);
        }
        let visible = matches!(f.view, View::Home | View::Scenes);
        if display.tv_input {
            let issue = h.seen.active_tv_source(now).issue();
            out.hint = format!("{issue}. Expected {}", t.tv_input);
            if visible {
                f.warning = !pending;
                f.notice = issue.into();
                f.detail = if pending { "Waiting" } else { "Timed out" }.into();
            }
        } else if visible {
            f.warning = !pending;
            if f.view == View::Scenes {
                f.notice = if pending { name } else { self.problem(now) }.into();
                f.detail = if display.waiting {
                    format!("Wait {} s", step.remaining.div_ceil(1000))
                } else if pending {
                    "Checking".into()
                } else {
                    "Blocked".into()
                };
            } else {
                f.notice = if pending {
                    format!("Checking {name}")
                } else {
                    out.detail.clone()
                };
            }
        }
        out
    }
}

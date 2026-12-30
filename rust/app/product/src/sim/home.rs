//! Populate the simulated face and the monitor's short readings from
//! the same room observation. Reuse their text buffers across ticks.
use super::Run;
use crate::room::*;
use media_clients::denon::{Command as Avr, Reading as Receiver};
use puck_policy::model::{Face, Playback, Scene, SceneTile, View};
use std::fmt::Write;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Home {
    pub input: String,
    pub status: String,
    pub note: String,
    pub audio: String,
    pub tv: &'static str,
    pub playback: &'static str,
    pub has_input: bool,
}
impl Home {
    pub fn public_input(&self) -> &str {
        if self.has_input {
            public_route(&self.input)
        } else {
            &self.input
        }
    }
    pub fn readings(&self, run: &Run, now: u64) -> String {
        let mut line = format!(
            "{}\t{}\t{}\t{}",
            self.public_input(),
            self.tv,
            self.playback,
            self.audio
        );
        for slot in 0..run.host.cfg.switches().len() {
            line.push('\t');
            line.push_str(switch_reading(run, slot, now));
        }
        line
    }
}
pub fn switch_reading(run: &Run, slot: usize, now: u64) -> &'static str {
    let h = &run.host;
    let reading = h.seen.outlet(slot);
    if reading.expired(now)
        || (h.status().command.slot as usize == slot && stale(h.status(), &h.seen, now))
    {
        return "Stale";
    }
    match reading.at(now) {
        Power::On => "On",
        Power::Off => "Off",
        Power::Unknown => "Unknown",
    }
}
impl Home {
    fn receiver_audio(&mut self, reading: &Receiver) {
        self.audio.clone_from(&reading.zone.mode);
        let Some(signal) = &reading.signal else {
            return;
        };
        if let Some(level) = signal.compression {
            self.audio.push_str("  /  Compression ");
            self.audio.push_str(audio_value(Avr::Compression(level)));
        }
        if let Some(level) = signal.dynamic_volume {
            self.audio.push_str("  /  Dynamic Vol ");
            self.audio.push_str(audio_value(Avr::DynamicVolume(level)));
        }
    }

    fn observe(&mut self, h: &Host, now: u64) {
        let s = &h.seen;
        let avr = s.receiver.at(now);
        let input = if s.input.predates(s.receiver.since()) {
            ""
        } else {
            s.input.text(now)
        };
        self.has_input = avr == Power::On && !input.is_empty();
        let source = if avr == Power::Off {
            "Standby"
        } else if self.has_input {
            input
        } else {
            "Unknown"
        };
        source.clone_into(&mut self.input);
        self.tv = match s.tv.at(now) {
            Power::On => "On",
            Power::Off => "Standby",
            Power::Unknown => "Unknown",
        };
        self.playback = "None";
        self.audio.clear();
        self.note.clear();
    }

    fn player(&mut self, f: &mut Face, h: &Host, now: u64, idle: bool, mapped: bool) {
        let player = &h.player;
        f.active = if f.controls.playback || f.controls.navigation {
            h.routed
        } else {
            Scene::Off
        };
        if f.controls.playback {
            self.playback = h.routed.name();
            self.playback.clone_into(&mut f.source);
            f.audio.clone_from(&player.audio);
            f.video.clone_from(&player.video);
            f.detail.clone_from(&player.title);
            f.show_playback(player.clock, now);
            let status = if f.playing { "Playing" } else { "Paused" };
            status.clone_into(&mut self.status);
            return;
        }

        f.show_playback(Playback::default(), now);
        f.video.clear();
        f.detail.clear();
        let source = if idle { "Room" } else { self.input.as_str() };
        source.clone_into(&mut f.source);
        let unknown = h.seen.receiver.at(now) == Power::Unknown;
        if unknown {
            self.playback = "Unknown";
        } else if mapped {
            self.playback = "Waiting";
        }
        let status = if idle {
            "Room off"
        } else if !h.connected() {
            "Disconnected"
        } else if h.following() && !self.has_input {
            "Room state unknown"
        } else if !mapped {
            "No player"
        } else if h.following() {
            "Waiting for player"
        } else if unknown {
            "Denon unavailable"
        } else {
            self.status.clear();
            self.status.push_str("Switching to ");
            self.status.push_str(h.target.playback.name());
            f.audio.clone_from(&self.status);
            return;
        };
        status.clone_into(&mut f.audio);
        status.clone_into(&mut self.status);
    }

    fn tiles(f: &mut Face, h: &Host, mapped: bool) {
        let scene = &h.target;
        let confirmed = !h.following()
            && !h.pending()
            && h.status().phase == Phase::Ready
            && (!mapped || f.controls.playback);
        if confirmed && f.controls.playback {
            f.preset.clone_from(&scene.label);
        } else {
            f.preset.clear();
        }
        for (i, tile) in f.scene_tiles.iter_mut().enumerate() {
            if let Some(t) = h.cfg.targets.get(i + 1) {
                tile.label.clone_from(&t.label);
                tile.icon = t.playback;
                tile.selected = confirmed && t.id == scene.id;
            } else {
                *tile = SceneTile::default();
            }
        }
    }

    fn ready(&mut self, f: &mut Face, h: &Host, r: &Receiver, now: u64, idle: bool, mapped: bool) {
        let scene = &h.target;
        let s = &h.seen;
        if !h.connected() && f.view == View::Scenes {
            f.notice.push_str("Offline");
        } else if idle && !h.room_off(now) {
            "Room state unknown".clone_into(&mut f.audio);
            self.status.clone_from(&f.audio);
            f.notice.push_str("Check room");
        } else if !h.tv_route_matches(now) {
            f.notice.push_str(s.active_tv_source(now).issue());
        } else if mapped && !f.controls.playback && !h.following() {
            self.playback = "Unknown";
            f.notice.push_str(if s.receiver.at(now) == Power::Unknown {
                "Reading expired"
            } else {
                "Check input"
            });
        } else if let Some(missing) = scene
            .switches
            .after_route
            .iter()
            .find(|v| s.outlet(v.slot).at(now) == Power::Unknown)
        {
            write!(
                f.notice,
                "{} unavailable",
                h.cfg.switches()[missing.slot].label
            )
            .expect("writing to String");
            self.note.clone_from(&f.notice);
        } else if self.has_input && (h.following() || scene.audio.commands().next().is_some()) {
            self.receiver_audio(r);
            if let Some((setting, _)) = scene
                .audio
                .commands()
                .find(|(_, value)| r.matches(*value).is_none())
            {
                write!(f.notice, "{} unavailable", setting.label()).expect("writing to String");
                self.note.clone_from(&f.notice);
            }
        }
        f.warning = !f.notice.is_empty();
    }

    pub fn show(&mut self, f: &mut Face, run: &Run, r: &Receiver, now: u64) {
        let h = &run.host;
        self.observe(h, now);
        let idle = h.off(now);
        let mapped = if h.following() {
            h.routed != Scene::Off
        } else {
            h.target.playback != Scene::Off && !h.target.input.is_empty()
        };
        let phase = h.status().phase;
        f.notice.clear();
        f.warning = false;
        f.can_turn_off = h.connected() && !idle;
        f.scene_pending = h.pending();
        f.can_retry_off = h.connected() && h.shutting_down() && phase == Phase::Failed;
        f.controls = h.controls(now);
        self.player(f, h, now, idle, mapped);
        Self::tiles(f, h, mapped);
        if phase == Phase::Ready {
            self.ready(f, h, r, now, idle, mapped);
        } else {
            transition(f, self, h, now);
            if idle {
                let status = if phase == Phase::Failed {
                    "Shutdown paused"
                } else {
                    "Shutting down"
                };
                status.clone_into(&mut f.audio);
            }
        }
    }
}
fn transition(f: &mut Face, d: &mut Home, h: &Host, now: u64) {
    let off = h.shutting_down();
    let step = h.status();
    let seconds = step.remaining.div_ceil(1000);
    let cmd = step.command;
    let name = device(cmd, h.cfg.switches());
    let group = h.group_label(step);
    match step.phase {
        _ if cmd.device == Device::TvInput => {
            f.notice = h.seen.active_tv_source(now).issue().into();
            f.warning = step.phase == Phase::Failed;
            f.detail = if f.warning { "Timed out" } else { "Waiting" }.into();
            d.status.clone_from(&f.notice);
            d.note = format!("{} for {}", f.detail, h.target.tv_input);
        }
        Phase::Finishing => {
            let limit = format!("Up to {seconds} s");
            d.status = "Finishing prior request".into();
            d.note = format!("{name}   /   {limit}");
            f.notice = if off { name } else { "Prior request pending" }.into();
            if !f.controls.playback {
                f.detail = if off { limit } else { name.into() };
            }
        }
        Phase::Lead | Phase::Settling => {
            let lead = step.phase == Phase::Lead;
            let countdown = format!("in {seconds} s");
            let action = format!("{name} {}", power(cmd.power));
            d.status = format!("{action} {countdown}");
            d.note = if lead {
                "Rechecking power guard"
            } else {
                "Receiver settling"
            }
            .into();
            f.notice = if lead && off {
                action
            } else {
                d.status.clone()
            };
            if lead && off {
                f.detail = countdown;
            }
        }
        Phase::Skipped => {
            f.warning = true;
            d.status = format!("{name} skipped");
            f.notice.clone_from(&d.status);
            d.note = "Optional switch timed out".into();
        }
        Phase::Failed => {
            d.status = format!("{name} timed out");
            f.notice = if off { name.into() } else { d.status.clone() };
            f.warning = true;
            if off {
                f.detail = "Timed out".into();
            }
            d.note = h.blocked(cmd, now).into();
            if d.note.is_empty() {
                d.note = "Check the device and retry.".into();
            }
        }
        Phase::Missing if step.remaining > 0 => {
            d.status = format!("Waiting for {name}");
            f.notice.clone_from(&d.status);
            d.note = format!("{seconds} s remaining");
            if !f.controls.playback {
                f.detail.clone_from(&d.note);
            }
        }
        _ => {
            d.status = format!(
                "{}{name}",
                if cmd.device == Device::Audio {
                    "Setting "
                } else {
                    "Waiting for "
                }
            );
            let n = step.attempt;
            let max = h.cfg.max_attempts;
            let missing = step.phase == Phase::Missing;
            let reason = if stale(step, &h.seen, now) {
                "Stale reading"
            } else if missing {
                "No reading"
            } else {
                "Checking state"
            };
            d.note = format!("{n}/{max}  /  {reason}");
            f.warning = missing;
            f.notice = if off {
                name.into()
            } else if missing {
                format!("{name} unavailable")
            } else {
                d.status.clone()
            };
            if off {
                f.detail = if missing { reason } else { "Waiting" }.into();
            } else if !f.controls.playback {
                f.detail = format!("Attempt {n} of {max}");
            }
        }
    }
    if !group.is_empty() {
        d.note = format!("{group}  /  {}", d.note);
    }
}

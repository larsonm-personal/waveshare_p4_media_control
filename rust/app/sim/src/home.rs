//! Populate the simulated face and the monitor's short readings from
//! the same room observation. Reuse their text buffers across ticks.
use super::Run;
use avr_control::{Command as Avr, owned::Reading as Receiver};
use puck_dial::model::{Face, Playback, Scene, SceneTile, View};
use puck_room::*;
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
        || (h
            .status()
            .command
            .outlet()
            .is_some_and(|o| usize::from(o.slot) == slot)
            && stale(h.status(), &h.seen, now))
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
        let step = h.status();
        f.notice.clear();
        f.warning = false;
        f.can_turn_off = h.connected() && !idle;
        f.scene_pending = h.pending();
        f.can_retry_off = h.connected() && h.shutting_down() && step.phase == Phase::Failed;
        f.controls = h.controls(now);
        self.player(f, h, now, idle, mapped);
        Self::tiles(f, h, mapped);
        if step.phase == Phase::Ready {
            self.ready(f, h, r, now, idle, mapped);
        } else {
            self.transition(f, h, step, now).expect("writing to String");
            if idle {
                let status = if step.phase == Phase::Failed {
                    "Shutdown paused"
                } else {
                    "Shutting down"
                };
                status.clone_into(&mut f.audio);
            }
        }
    }

    fn transition(
        &mut self,
        face: &mut Face,
        host: &Host,
        step: Decision,
        now: u64,
    ) -> std::fmt::Result {
        self.status.clear();
        let cmd = step.command;
        let name = device(cmd, host.cfg.switches());
        let off = host.shutting_down();
        let seconds = step.remaining.div_ceil(1000);
        let group = host.group_label(step);
        if !group.is_empty() {
            write!(self.note, "{group}  /  ")?;
        }

        match step.phase {
            _ if cmd.device() == Device::TvInput => {
                face.notice
                    .push_str(host.seen.active_tv_source(now).issue());
                face.warning = step.phase == Phase::Failed;
                let progress = if face.warning { "Timed out" } else { "Waiting" };
                progress.clone_into(&mut face.detail);
                self.status.push_str(&face.notice);
                write!(self.note, "{progress} for {}", host.target.tv_input)?;
            }
            Phase::Finishing => {
                self.status.push_str("Finishing prior request");
                write!(self.note, "{name}   /   Up to {seconds} s")?;
                face.notice
                    .push_str(if off { name } else { "Prior request pending" });
                if !face.controls.playback {
                    face.detail.clear();
                    if off {
                        write!(face.detail, "Up to {seconds} s")?;
                    } else {
                        face.detail.push_str(name);
                    }
                }
            }
            Phase::Lead | Phase::Settling => {
                let lead = step.phase == Phase::Lead;
                self.note.push_str(if lead {
                    "Rechecking power guard"
                } else {
                    "Receiver settling"
                });
                let action = power(cmd.power());
                write!(self.status, "{name} {action} in {seconds} s")?;
                if lead && off {
                    write!(face.notice, "{name} {action}")?;
                    face.detail.clear();
                    write!(face.detail, "in {seconds} s")?;
                } else {
                    face.notice.push_str(&self.status);
                }
            }
            Phase::Skipped => {
                face.warning = true;
                write!(self.status, "{name} skipped")?;
                face.notice.push_str(&self.status);
                self.note.push_str("Optional switch timed out");
            }
            Phase::Failed => {
                write!(self.status, "{name} timed out")?;
                face.notice.push_str(if off { name } else { &self.status });
                face.warning = true;
                if off {
                    "Timed out".clone_into(&mut face.detail);
                }
                self.note.push_str(match host.blocked(cmd, now) {
                    "" => "Check the device and retry.",
                    reason => reason,
                });
            }
            Phase::Missing if step.remaining > 0 => {
                write!(self.status, "Waiting for {name}")?;
                face.notice.push_str(&self.status);
                write!(self.note, "{seconds} s remaining")?;
                if !face.controls.playback {
                    face.detail.clear();
                    write!(face.detail, "{seconds} s remaining")?;
                }
            }
            Phase::Send | Phase::Confirming | Phase::Missing => {
                self.checking(face, host, step, name, now)?;
            }
            Phase::Ready => unreachable!("ready scenes have no transition"),
        }
        Ok(())
    }

    fn checking(
        &mut self,
        face: &mut Face,
        host: &Host,
        step: Decision,
        name: &str,
        now: u64,
    ) -> std::fmt::Result {
        let action = if step.command.device() == Device::Audio {
            "Setting"
        } else {
            "Waiting for"
        };
        write!(self.status, "{action} {name}")?;
        let attempt = step.attempt;
        let max = host.cfg.max_attempts;
        let missing = step.phase == Phase::Missing;
        let reason = if stale(step, &host.seen, now) {
            "Stale reading"
        } else if missing {
            "No reading"
        } else {
            "Checking state"
        };
        write!(self.note, "{attempt}/{max}  /  {reason}")?;
        face.warning = missing;
        if host.shutting_down() {
            face.notice.push_str(name);
            let detail = if missing { reason } else { "Waiting" };
            detail.clone_into(&mut face.detail);
        } else {
            if missing {
                write!(face.notice, "{name} unavailable")?;
            } else {
                face.notice.push_str(&self.status);
            }
            if !face.controls.playback {
                face.detail.clear();
                write!(face.detail, "Attempt {attempt} of {max}")?;
            }
        }
        Ok(())
    }
}

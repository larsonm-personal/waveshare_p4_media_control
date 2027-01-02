//! Descriptions are derived from the same decision as the control loop.
//! Compose each log entry directly instead of building temporary fragments.
use super::*;
use std::fmt::{self, Display, Write};

pub fn device(cmd: Command, roles: &[Switch]) -> &str {
    match cmd.device() {
        Device::Audio => cmd.setting().map_or("Denon codec", AudioSetting::label),
        Device::Receiver => "Denon",
        Device::Tv => "TV",
        Device::Input => "Denon input",
        Device::TvInput => "TV input",
        Device::Outlet => cmd
            .outlet()
            .and_then(|o| roles.get(usize::from(o.slot)))
            .map_or("Switch", |s| &s.label),
        Device::None => "Scene",
    }
}
pub fn stale(step: Decision, s: &State, now: u64) -> bool {
    let (Phase::Missing, Command::Outlet(target)) = (step.phase, step.command) else {
        return false;
    };
    let r = s.outlet(usize::from(target.slot));
    r.expired(now) || r.at(now) != Power::Unknown
}

pub struct Request<'a> {
    name: &'a str,
    value: Option<&'static str>,
}

impl Display for Request<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(self.name)?;
        if let Some(value) = self.value {
            write!(out, " {value}")?;
        }
        Ok(())
    }
}

pub fn request<'a>(cmd: Command, target: &SceneTarget, roles: &'a [Switch]) -> Request<'a> {
    let value = match cmd.device() {
        Device::Input => Some(public_route(&target.input)),
        Device::Audio => cmd
            .setting()
            .and_then(|key| target.audio.command(key))
            .map(audio_value),
        _ => Some(power(cmd.power())),
    };
    Request {
        name: device(cmd, roles),
        value,
    }
}

impl Host {
    pub fn group_label(&self, step: Decision) -> &str {
        let index = if step.phase == Phase::Lead {
            self.cfg
                .plan
                .before_power_change
                .first()
                .map(|task| task.group)
        } else {
            step.command.outlet().map(|o| usize::from(o.group))
        };
        index
            .and_then(|n| self.cfg.plan.groups.get(n))
            .map_or("", |g| &g.label)
    }
    pub fn blocked(&self, cmd: Command, now: u64) -> &'static str {
        if cmd.device() == Device::TvInput {
            return self.seen.active_tv_source(now).issue();
        }
        if cmd.outlet().is_none_or(|o| o.optional) {
            return "";
        }
        let t = &self.target;
        match (t.receiver, self.seen.receiver.at(now)) {
            (Power::Off, Power::On) => "Denon standby blocked",
            (Power::On, Power::Off) => "Denon startup blocked",
            _ if self.linked => match (t.tv, self.seen.tv.at(now)) {
                (Power::Off, Power::On) => "Linked TV standby blocked",
                (Power::On, Power::Off) => "Linked TV startup blocked",
                _ => "",
            },
            _ => "",
        }
    }

    pub(super) fn report(&mut self, now: u64, previous: u32, channel: &str) {
        let step = self.status();
        if step.command.device() == Device::Audio && self.target.codec.is_some() {
            match step.phase {
                Phase::Missing => self.log.line(
                    now,
                    format!(
                        "Waiting for a fresh Denon codec reading (up to {} ms)",
                        self.cfg.timeout
                    ),
                ),
                Phase::Failed => self.log.line(now, "Stopped. Denon codec timed out"),
                _ => {}
            }
            return;
        }
        let retry = step.attempt > 1 && step.attempt != previous;
        if step.phase == Phase::Confirming && !retry {
            return;
        }
        let mut line = String::with_capacity(96);
        self.write_message(&mut line, now, step, retry, channel)
            .expect("writing to String");
        self.log.line(now, line);
    }

    fn write_message(
        &self,
        out: &mut String,
        now: u64,
        step: Decision,
        retry: bool,
        channel: &str,
    ) -> fmt::Result {
        use Phase::*;
        let cmd = step.command;
        let cfg = &self.cfg;
        let name = device(cmd, cfg.switches());
        let group = self.group_label(step);
        let n = step.attempt;
        let retries = cfg.max_attempts.saturating_sub(1);
        if retry && matches!(step.phase, Send | Missing | Finishing | Confirming) {
            let kind = if step.phase == Send { "Write" } else { "Read" };
            write!(out, "{kind} retry {}/{retries}  ", n - 1)?;
        }

        let action = || request(cmd, &self.target, cfg.switches());
        match step.phase {
            Send => write!(out, "Sent {} via {channel}", action())?,
            Missing if cmd.device() == Device::TvInput => write!(
                out,
                "{}. Waiting for {} (no write)",
                self.seen.active_tv_source(now).issue(),
                self.target.tv_input
            )?,
            Missing => {
                let warning = if stale(step, &self.seen, now) {
                    "stale, "
                } else {
                    ""
                };
                write!(out, "Waiting for {name} reading ({warning}no write)")?;
            }
            Skipped => write!(
                out,
                "Skipped optional switch {name} after {n} attempt{}",
                if n == 1 { "" } else { "s" }
            )?,
            Failed => {
                write!(out, "Stopped. {name} timed out")?;
                if n != 0 {
                    write!(out, " on attempt {n}/{}", cfg.max_attempts)?;
                }
                let blocked = self.blocked(cmd, now);
                if !blocked.is_empty() {
                    write!(out, ". {blocked}")?;
                }
            }
            Finishing => write!(out, "Waiting for earlier {name} request to finish")?,
            Lead => write!(
                out,
                "Protected switches off. Recheck in {} ms before {}",
                step.remaining,
                action()
            )?,
            Settling => write!(
                out,
                "Waiting {} ms for Denon before {}",
                step.remaining,
                action()
            )?,
            Ready if self.target.playback == Scene::Shield => {
                return write!(out, "{} route confirmed", self.target.label);
            }
            Ready => return write!(out, "{} ready", self.target.label),
            Confirming => write!(out, "Waiting for {name} confirmation")?,
        }

        if matches!(step.phase, Send | Missing | Confirming) {
            write!(out, "  [{} ms timeout", cfg.timeout)?;
            if n == 1 {
                let unit = if retries == 1 { "retry" } else { "retries" };
                write!(out, ", {retries} {unit}")?;
            }
            out.push(']');
        }
        if !group.is_empty() {
            write!(out, "  [{group}]")?;
        }
        Ok(())
    }
}

//! Simulation owns time and equipment. Each selected goal gets a fresh
//! transcript that suppresses repeated states but prints every request.
use puck_config::Result;
use puck_config::{Config, SceneTarget};
use puck_room::*;
use puck_sim::{Equipment, Fault, Run, TvLink};
use std::{
    fmt::{self, Write},
    sync::Arc,
};

const TICK: u64 = 125;

pub(super) enum SwitchMode {
    Initial(Power),
    Fault(Fault),
}
impl SwitchMode {
    pub fn parse(mode: &str) -> Option<Self> {
        match mode {
            "on" => Some(Self::Initial(Power::On)),
            "off" => Some(Self::Initial(Power::Off)),
            name => Fault::named(name).map(Self::Fault),
        }
    }
}
pub(super) struct SwitchTest {
    slot: usize,
    mode: SwitchMode,
}
impl SwitchTest {
    pub fn resolve(cfg: &Config, id: &str, mode: SwitchMode) -> Result<Self> {
        let slot = cfg
            .switches()
            .iter()
            .position(|r| r.id == id)
            .ok_or("Unknown switch ID. Choose a switch from this room.")?;
        Ok(Self { slot, mode })
    }
    fn apply(&self, equipment: &mut Equipment) {
        match self.mode {
            SwitchMode::Initial(power) => equipment.outlets[self.slot] = power,
            SwitchMode::Fault(fault) => equipment.set_fault(fault, self.slot),
        }
    }
}

pub(super) fn compare(cfg: &Config, scenes: &[usize], test: Option<SwitchTest>) {
    let mut d = Equipment::new(cfg, TvLink::Independent, false, None);
    if let Some(test) = test {
        test.apply(&mut d);
    }
    let mut seen = State::default();
    d.read(&mut seen, 0);
    println!(
        "Offline preview from {}. No commands. {} attempts available per step.",
        cfg.targets[cfg.initial].id, cfg.max_attempts
    );
    let show = |i: usize| {
        let t = &cfg.targets[i];
        println!("\n{} [{}]", t.label, t.id);
        for g in preview(cfg, t, &seen, &d.avr, 0) {
            let status = match g.matches {
                None => "unknown",
                Some(true) => "match",
                Some(false) => "different",
            };
            print!(
                "  {}  {}  expected {}  observed {}  [{status}]",
                g.phase, g.property, g.expected, g.observed
            );
            if !g.note.is_empty() {
                print!("  {}", g.note);
            }
            println!();
        }
    };
    if scenes.is_empty() {
        for i in 0..cfg.targets.len() {
            show(i);
        }
    } else {
        for &i in &scenes[1..] {
            show(i);
        }
    }
}
fn line(now: u64, label: &str, text: impl fmt::Display) {
    println!("{now:>7} ms   {label:<10}{text}");
}

fn observed(line: &mut String, host: &Host, now: u64) -> fmt::Result {
    let state = &host.seen;
    let avr = state.receiver.at(now);
    line.clear();
    write!(line, "Denon {}", power(avr))?;
    if avr == Power::On {
        write!(line, " ({})", public_route(state.input.text(now)))?;
    }
    write!(line, "   TV {}", power(state.tv.at(now)))?;
    for (i, role) in host.cfg.switches().iter().enumerate() {
        write!(line, "   {} {}", role.label, power(state.outlet(i).at(now)))?;
    }
    Ok(())
}

#[derive(Default)]
struct Transcript {
    previous: (Phase, u32),
    last: String,
    state: String,
    rule_shown: bool,
}

impl Transcript {
    fn report(
        &mut self,
        now: u64,
        host: &Host,
        devices: &Equipment,
        resolved: &SceneTarget,
    ) -> Phase {
        if !self.rule_shown && !host.branch.is_empty() {
            line(now, "Rule", &host.branch);
            self.rule_shown = true;
        }
        if devices.linked_change {
            line(
                now,
                "Effect",
                format_args!(
                    "Denon {} with TV power change",
                    power(host.seen.receiver.at(now))
                ),
            );
        }

        observed(&mut self.state, host, now).expect("writing to String");
        let step = host.status();
        match step.phase {
            Phase::Failed => {
                let name = device(step.command, host.cfg.switches());
                line(now, "Stopped", format_args!("{name} timed out"));
                line(now, "State", &self.state);
            }
            Phase::Ready => {
                for (setting, value) in resolved.audio.commands() {
                    if devices.avr.matches(value).is_none() {
                        line(
                            now,
                            "Skipped",
                            format_args!("{} unavailable", setting.label()),
                        );
                    }
                }
                line(now, "Ready", &self.state);
            }
            phase => {
                if self.state != self.last {
                    line(now, "State", &self.state);
                }
                if phase == Phase::Send || self.previous != (phase, step.attempt) {
                    describe_step(now, host, resolved, step);
                }
                std::mem::swap(&mut self.last, &mut self.state);
                self.previous = (phase, step.attempt);
            }
        }
        step.phase
    }
}

fn describe_step(now: u64, host: &Host, resolved: &SceneTarget, step: Decision) {
    let cmd = step.command;
    let limit = host.cfg.max_attempts;
    let name = device(cmd, host.cfg.switches());
    let n = step.attempt;
    let ms = step.remaining;
    match step.phase {
        Phase::Send => line(
            now,
            "Request",
            format_args!(
                "{}  [{n}/{limit}]",
                request(cmd, resolved, host.cfg.switches())
            ),
        ),
        Phase::Skipped => line(
            now,
            "Skipped",
            format_args!("{name} optional switch timed out"),
        ),
        Phase::Finishing => line(
            now,
            "Wait",
            format_args!("Earlier {name} request still in flight  [up to {ms} ms]"),
        ),
        Phase::Missing if cmd.device() == Device::TvInput => line(
            now,
            "Wait",
            format_args!(
                "{}. Waiting for {}  [{n}/{limit}]",
                host.seen.active_tv_source(now).issue(),
                resolved.tv_input
            ),
        ),
        Phase::Missing if ms != 0 => {
            line(now, "Wait", format_args!("{name} reading  [up to {ms} ms]"))
        }
        Phase::Missing => line(
            now,
            "Wait",
            format_args!(
                "{name} reading {}  [{n}/{limit}]",
                if stale(step, &host.seen, now) {
                    "stale"
                } else {
                    "missing"
                }
            ),
        ),
        Phase::Confirming => line(now, "Wait", format_args!("Confirm {name}")),
        Phase::Lead => line(
            now,
            "Wait",
            format_args!("{ms} ms after protected switches report off, then recheck"),
        ),
        Phase::Settling => line(
            now,
            "Wait",
            format_args!("{ms} ms for receiver to settle before {name} on"),
        ),
        Phase::Ready | Phase::Failed => {}
    }
}

pub(super) fn rehearse(
    cfg: Arc<Config>,
    scenes: &[usize],
    test: Option<SwitchTest>,
    interrupt: Option<u64>,
    link: TvLink,
) -> bool {
    let mut run = Run::new(Arc::clone(&cfg), link != TvLink::Independent);
    let mut devices = Equipment::new(&cfg, link, false, None);
    run.tick(&mut devices, 0);
    let mut now = 0;
    let limit = cfg.max_attempts;
    println!(
        "Offline simulation   |   {TICK} ms ticks   |   {} ms per attempt   |   {limit} max attempts per step",
        cfg.timeout
    );
    if link != TvLink::Independent {
        println!("Simulated HDMI-CEC   |   {}", link.description());
    }
    for (i, &index) in scenes.iter().enumerate() {
        let target = &cfg.targets[index];
        println!();
        line(now, if i == 0 { "Start" } else { "Select" }, &target.label);
        if i == 1
            && let Some(test) = &test
        {
            test.apply(&mut devices);
        }
        if i != 0 {
            run.select(target, now);
            run.tick(&mut devices, now);
        }
        let stop_at = if i == 1 {
            interrupt.map(|ms| now + ms)
        } else {
            None
        };
        let mut transcript = Transcript::default();
        loop {
            let resolved = if i == 0 { target } else { &run.host.target };
            match transcript.report(now, &run.host, &devices, resolved) {
                Phase::Failed => return false,
                Phase::Ready => {
                    now += TICK;
                    break;
                }
                _ => {}
            }
            if let Some(at) = stop_at
                && now + TICK >= at
            {
                now = at;
                line(now, "Interrupt", &target.label);
                break;
            }
            now += TICK;
            run.tick(&mut devices, now);
        }
    }
    true
}

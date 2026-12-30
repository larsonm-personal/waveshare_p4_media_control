//! Offline scene preview and deterministic fault rehearsal.
use puck_product::{
    config::{Config, files},
    desktop::settings,
    prelude::*,
    room::*,
    sim::*,
};
use std::{env, fs, path::Path, sync::Arc};
const USAGE: &str = r#"puck_plan [--goals] [--config FILE|DIR] [--tv-link standby|both] [--switch ID on|off|normal|slow|lost|stale|stuck] [--interrupt-ms N] [START GOAL ...]
Choose off or a configured scene ID. The default is off, the initial scene, then off.
--goals compares each goal with the same simulated start without sending commands.
With no scene IDs it compares all scenes with the startup state. DIR reads the wheel files, including pages/.
The first scene sets the starting state. --plug-b MODE is shorthand for --switch sub_b MODE.
With --tv-link the Denon follows TV standby only, or both TV power commands.
With --interrupt-ms N, replace an unfinished first goal after N ms with the next goal.
Offline simulation only. Uses built-in factory settings unless given a file.
"#;

#[derive(Default)]
struct SwitchTest {
    id: String,
    fault: Fault,
    initial: Power,
    slot: usize,
}
impl SwitchTest {
    fn resolve(&mut self, cfg: &Config) -> Result<()> {
        if !self.id.is_empty() {
            self.slot = cfg
                .switches()
                .iter()
                .position(|r| r.id == self.id)
                .ok_or("Unknown switch ID. Choose a switch from this room.")?;
        }
        Ok(())
    }
    fn apply(&self, d: &mut Equipment) {
        if self.id.is_empty() {
            return;
        }
        if self.initial != Power::Unknown {
            d.outlets[self.slot] = self.initial;
        } else {
            d.set_fault(self.fault, self.slot);
        }
    }
}
fn observed(state: &State, cfg: &Config, now: u64) -> String {
    let avr = state.receiver.at(now);
    let mut line = format!("Denon {}", power(avr));
    if avr == Power::On {
        line += &format!(" ({})", public_route(state.input.text(now)));
    }
    line += &format!("   TV {}", power(state.tv.at(now)));
    for (i, r) in cfg.switches().iter().enumerate() {
        line += &format!("   {} {}", r.label, power(state.outlet(i).at(now)));
    }
    line
}
fn settings_for(path: &str) -> Result<Config> {
    if path.is_empty() {
        return Ok((*files::factory().model).clone());
    }
    let path = Path::new(path);
    if !path.is_dir() {
        return settings::parse(&settings::read(path)?);
    }
    let live = path.join("room.jsonc").exists();
    let source = puck_policy::documents::FILES
        .iter()
        .map(|item| {
            let name = if live {
                item.name.to_string()
            } else {
                format!("{}.json", item.name.trim_end_matches(".jsonc"))
            };
            fs::read_to_string(path.join(&name)).map_err(|_| format!("Cannot open {name}"))
        })
        .collect::<Result<Vec<_>>>()?;
    settings::parse(&files::assemble(&source)?)
}
fn compare(cfg: &Config, scenes: &[usize], test: &SwitchTest) {
    let mut d = Equipment::new(cfg, TvLink::Independent, false, None);
    test.apply(&mut d);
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
        (0..cfg.targets.len()).for_each(show);
    } else {
        scenes[1..].iter().copied().for_each(show);
    }
}
fn line(now: u64, label: &str, text: impl std::fmt::Display) {
    println!("{now:>7} ms   {label:<10}{text}");
}
fn rehearse(
    cfg: Arc<Config>,
    scenes: &[usize],
    test: &SwitchTest,
    interrupt: u64,
    link: TvLink,
) -> bool {
    let mut run = Run::new(cfg.clone(), link != TvLink::Independent);
    let mut d = Equipment::new(&cfg, link, false, None);
    run.tick(&mut d, 0);
    let mut now = 0;
    let limit = cfg.max_attempts;
    println!(
        "Offline simulation   |   125 ms ticks   |   {} ms per attempt   |   {limit} max attempts per step",
        cfg.timeout
    );
    if link != TvLink::Independent {
        println!("Simulated HDMI-CEC   |   {}", link.description());
    }
    for (i, &index) in scenes.iter().enumerate() {
        let target = &cfg.targets[index];
        println!();
        line(now, if i == 0 { "Start" } else { "Select" }, &target.label);
        if i != 0 {
            if i == 1 {
                test.apply(&mut d);
            }
            run.select(target, now);
            run.tick(&mut d, now);
        }
        let at = if i == 1 && interrupt > 0 {
            now + interrupt
        } else {
            0
        };
        let mut previous = Phase::Ready;
        let mut attempt = 0;
        let mut last = String::new();
        let mut reported = false;
        loop {
            let h = &run.host;
            let seen = &h.seen;
            let resolved = if i == 0 { target } else { &h.target };
            if !reported && !h.branch.is_empty() {
                line(now, "Rule", &h.branch);
                reported = true;
            }
            let step = h.status();
            let cmd = step.command;
            let state = observed(seen, &cfg, now);
            let name = device(cmd, cfg.switches());
            if d.linked_change {
                line(
                    now,
                    "Effect",
                    format!(
                        "Denon {} with TV power change",
                        power(seen.receiver.at(now))
                    ),
                );
            }
            let n = step.attempt;
            let ms = step.remaining;
            if step.phase == Phase::Failed {
                line(now, "Stopped", format!("{name} timed out"));
                line(now, "State", state);
                return false;
            }
            if step.phase == Phase::Ready {
                for (setting, value) in resolved.audio.commands() {
                    if d.avr.matches(value).is_none() {
                        line(now, "Skipped", format!("{} unavailable", setting.label()));
                    }
                }
                line(now, "Ready", state);
                now += 125;
                break;
            }
            if state != last {
                line(now, "State", &state);
            }
            if step.phase == Phase::Send {
                line(
                    now,
                    "Request",
                    format!("{}  [{n}/{limit}]", request(cmd, resolved, cfg.switches())),
                );
            } else if step.phase != previous || n != attempt {
                match step.phase {
                    Phase::Skipped => {
                        line(now, "Skipped", format!("{name} optional switch timed out"))
                    }
                    Phase::Finishing => line(
                        now,
                        "Wait",
                        format!("Earlier {name} request still in flight  [up to {ms} ms]"),
                    ),
                    Phase::Missing if cmd.device == Device::TvInput => line(
                        now,
                        "Wait",
                        format!(
                            "{}. Waiting for {}  [{n}/{limit}]",
                            seen.active_tv_source(now).issue(),
                            resolved.tv_input
                        ),
                    ),
                    Phase::Missing if ms != 0 => {
                        line(now, "Wait", format!("{name} reading  [up to {ms} ms]"))
                    }
                    Phase::Missing => line(
                        now,
                        "Wait",
                        format!(
                            "{name} reading {}  [{n}/{limit}]",
                            if stale(step, seen, now) {
                                "stale"
                            } else {
                                "missing"
                            }
                        ),
                    ),
                    Phase::Confirming => line(now, "Wait", format!("Confirm {name}")),
                    Phase::Lead => line(
                        now,
                        "Wait",
                        format!("{ms} ms after protected switches report off, then recheck"),
                    ),
                    Phase::Settling => line(
                        now,
                        "Wait",
                        format!("{ms} ms for receiver to settle before {name} on"),
                    ),
                    _ => {}
                }
            }
            if at != 0 && now + 125 >= at {
                now = at;
                line(now, "Interrupt", &target.label);
                break;
            }
            last = state;
            previous = step.phase;
            attempt = n;
            now += 125;
            run.tick(&mut d, now);
        }
    }
    true
}
fn run() -> Result<bool> {
    let mut args = env::args().skip(1);
    let mut path = String::new();
    let mut test = SwitchTest::default();
    let mut link = TvLink::Independent;
    let mut interrupt = 0;
    let mut goals = false;
    let mut ids = Vec::new();
    while let Some(arg) = args.next() {
        let mut next = || args.next().ok_or(USAGE);
        match arg.as_str() {
            "--help" => {
                print!("{USAGE}");
                return Ok(true);
            }
            "--goals" => goals = true,
            "--config" => path = next()?,
            "--tv-link" => link = TvLink::parse(&next()?)?,
            "--interrupt-ms" => {
                let value = next()?;
                interrupt = value
                    .parse::<u32>()
                    .ok()
                    .filter(|v| *v != 0 && !value.starts_with('+'))
                    .ok_or("Expected a positive whole number of milliseconds.")?;
            }
            "--plug-b" | "--switch" => {
                if !test.id.is_empty() {
                    return Err("Choose one switch per rehearsal.".into());
                }
                test.id = if arg == "--plug-b" {
                    "sub_b".into()
                } else {
                    next()?
                };
                if test.id.is_empty() {
                    return Err("Expected a switch ID.".into());
                }
                match next()?.as_str() {
                    "on" => test.initial = Power::On,
                    "off" => test.initial = Power::Off,
                    v => test.fault = Fault::named(v).ok_or(USAGE)?,
                }
            }
            v if !v.is_empty() && !v.starts_with('-') => ids.push(arg),
            _ => return Err(USAGE.into()),
        }
    }
    if interrupt > 0 && ids.len() < 3 {
        return Err("Use --interrupt-ms N with a start, a goal and a replacement scene.".into());
    }
    if ids.len() == 1 {
        return Err(USAGE.into());
    }
    let mut cfg = settings_for(&path)?;
    test.resolve(&cfg)?;
    let mut scenes = ids
        .iter()
        .map(|id| {
            cfg.scene_index(id)
                .ok_or_else(|| format!("Unknown scene ID: {id}"))
        })
        .collect::<Result<Vec<usize>>>()?;
    if goals {
        if interrupt != 0 {
            return Err("Cannot interrupt a read-only preview.".into());
        }
        cfg.linked_tv = link != TvLink::Independent;
        if let Some(&start) = scenes.first() {
            cfg.initial = start;
        }
        compare(&cfg, &scenes, &test);
        return Ok(true);
    }
    if scenes.is_empty() {
        scenes = vec![0, cfg.initial.max(1), 0];
    }
    cfg.initial = scenes[0];
    Ok(rehearse(
        Arc::new(cfg),
        &scenes,
        &test,
        u64::from(interrupt),
        link,
    ))
}
fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
}

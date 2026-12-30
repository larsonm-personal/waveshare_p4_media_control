//! Offline scene preview and deterministic fault rehearsal.
mod rehearsal;
use puck_config::Result;
use puck_config::{Config, files};
use puck_sim::TvLink;
use puck_tools::settings;
use rehearsal::{SwitchMode, SwitchTest, compare, rehearse};
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};
const USAGE: &str = r#"puck_plan [--goals] [--config FILE|DIR] [--tv-link standby|both] [--switch ID on|off|normal|slow|lost|stale|stuck] [--interrupt-ms N] [START GOAL ...]
Choose off or a configured scene ID. The default is off, the initial scene, then off.
--goals compares each goal with the same simulated start without sending commands.
With no scene IDs it compares all scenes with the startup state. DIR reads the wheel files, including pages/.
The first scene sets the starting state. --plug-b MODE is shorthand for --switch sub_b MODE.
With --tv-link the Denon follows TV standby only, or both TV power commands.
With --interrupt-ms N, replace an unfinished first goal after N ms with the next goal.
Offline simulation only. Uses built-in factory settings unless given a file.
"#;

fn settings_for(path: Option<&Path>) -> Result<Config> {
    let Some(path) = path.filter(|p| !p.as_os_str().is_empty()) else {
        return Ok((*files::factory().model).clone());
    };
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
fn run() -> Result<bool> {
    let mut args = env::args().skip(1);
    let mut path = None;
    let mut switch = None;
    let mut link = TvLink::Independent;
    let mut interrupt = None;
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
            "--config" => path = Some(PathBuf::from(next()?)),
            "--tv-link" => link = TvLink::parse(&next()?)?,
            "--interrupt-ms" => {
                let value = next()?;
                let ms = value
                    .parse::<u32>()
                    .ok()
                    .filter(|v| *v != 0 && !value.starts_with('+'))
                    .ok_or("Expected a positive whole number of milliseconds.")?;
                interrupt = Some(u64::from(ms));
            }
            "--plug-b" | "--switch" => {
                if switch.is_some() {
                    return Err("Choose one switch per rehearsal.".into());
                }
                let id = if arg == "--plug-b" {
                    "sub_b".into()
                } else {
                    next()?
                };
                if id.is_empty() {
                    return Err("Expected a switch ID.".into());
                }
                let mode = SwitchMode::parse(&next()?).ok_or(USAGE)?;
                switch = Some((id, mode));
            }
            v if !v.is_empty() && !v.starts_with('-') => ids.push(arg),
            _ => return Err(USAGE.into()),
        }
    }
    if interrupt.is_some() && ids.len() < 3 {
        return Err("Use --interrupt-ms N with a start, a goal and a replacement scene.".into());
    }
    if ids.len() == 1 {
        return Err(USAGE.into());
    }
    let mut cfg = settings_for(path.as_deref())?;
    let test = match switch {
        Some((id, mode)) => Some(SwitchTest::resolve(&cfg, &id, mode)?),
        None => None,
    };
    let mut scenes = ids
        .iter()
        .map(|id| {
            cfg.scene_index(id)
                .ok_or_else(|| format!("Unknown scene ID: {id}"))
        })
        .collect::<Result<Vec<usize>>>()?;
    if goals {
        if interrupt.is_some() {
            return Err("Cannot interrupt a read-only preview.".into());
        }
        cfg.linked_tv = link != TvLink::Independent;
        if let Some(&start) = scenes.first() {
            cfg.initial = start;
        }
        compare(&cfg, &scenes, test);
        return Ok(true);
    }
    if scenes.is_empty() {
        scenes = vec![0, cfg.initial.max(1), 0];
    }
    cfg.initial = scenes[0];
    Ok(rehearse(Arc::new(cfg), &scenes, test, interrupt, link))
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

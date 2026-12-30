use json_values::{Json, JsonExt, json};
use puck_config::Result;
use puck_config::{self as config, Config, files, roles, validation::check, wheel};
use puck_policy::documents::{self as doc, Section};
use puck_tools::settings::{self, Action, LOCAL, PREVIOUS};
use std::collections::BTreeSet;
use std::{fs, path::Path};

const USAGE: &str = "puck_config check [FILE]
puck_config links [WHEEL [LINKS]]   Check switch assignments offline, hiding private entity IDs
puck_config switches FILE [--json]  Preview version 4 switch targets or print a resolved plan
puck_config export [FILE]
puck_config compile-dial FILE|DIR    Print validated dial data for a v4 wheel or defaults directory
puck_config defaults                 Print the built-in factory configuration
puck_config apply FILE [--save]
puck_config restore [--save]         Recover the previous local settings
puck_config restore-defaults [--save]  Return to the built-in factory configuration
Apply and restore keep the local Denon limit. Factory reset disables volume control.
Only simulator settings are changed. Without --save, changes are previews.";

fn links(source: &Json, connections: &Json) -> Result<()> {
    let cfg = settings::parse(source)?;
    let links = roles::resolve(
        cfg.switches(),
        connections.get("home_assistant").unwrap_or(&Json::object()),
    )?;
    println!("Offline switch assignments. No connection attempted.");
    if cfg.switches().is_empty() {
        println!("No switches in this room.");
    }
    for (role, id) in cfg.switches().iter().zip(links.entities) {
        println!(
            "{}   {}   {}",
            role.id,
            role.label,
            if id.is_empty() { "Unlinked" } else { "Linked" }
        );
    }
    if links.unused != 0 {
        println!("Unused assignments   {}", links.unused);
    }
    Ok(())
}
fn strict(doc: &Json) -> Result<()> {
    for (name, _) in doc.fields() {
        if !doc::ROOM.contains(&name)
            && !matches!(
                name,
                "denon" | "home_assistant" | "display" | "pages" | "scenes"
            )
        {
            return Err("Unknown field at wheel".into());
        }
    }
    Ok(())
}
fn preview(resolved: &roles::Resolved) -> String {
    let plan = &resolved.plan;
    use std::fmt::Write;
    let mut out = String::from("Offline switch preview. No equipment commands.\n");
    let count = plan.roles.switches.len();
    let _ = writeln!(
        out,
        "{count} Home Assistant switch{} with state feedback",
        if count == 1 { "" } else { "es" }
    );
    let show = |out: &mut String, phase: &str, t: &roles::Target| {
        let s = &plan.roles.switches[t.slot];
        let _ = write!(
            out,
            "  {phase} / {} / {} ({}) {} / {}",
            plan.groups[t.group].label,
            s.label,
            s.id,
            if t.on { "on" } else { "off" },
            if t.required { "required" } else { "optional" }
        );
        if t.receiver_on_ms != 0 {
            let _ = write!(out, " / receiver on for {} ms", t.receiver_on_ms);
        }
        out.push('\n');
    };
    if !plan.before_power_change.is_empty() {
        let _ = writeln!(
            out,
            "\nReceiver guard / {} ms off before standby",
            plan.off_lead_ms
        );
        for t in &plan.before_power_change {
            show(&mut out, "Before power change", t);
        }
    }
    for (i, p) in std::iter::once(&plan.new_scene_defaults)
        .chain(resolved.scenes.iter().map(|s| &s.phases))
        .enumerate()
    {
        if i == 0 {
            out.push_str("\nNew scene template (receiver on)\n");
        } else if i == 1 {
            out.push_str("\nAll off (off)\n");
        } else {
            let s = &resolved.scenes[i - 1];
            let _ = writeln!(out, "\n{} ({})", s.label, s.id);
        }
        for t in &p.before {
            show(&mut out, "Before", t);
        }
        for t in &p.after_route {
            show(&mut out, "After route", t);
        }
        if p.before.is_empty() && p.after_route.is_empty() {
            out.push_str("  No switch requests\n");
        }
    }
    out
}

fn switches(path: &str, serialize: bool) -> Result<()> {
    let source = settings::read(path)?;
    strict(&source)?;
    let mut plan = wheel::select(&source, doc::PLAN);
    if let Some(v) = source.get("properties") {
        plan["properties"] = v.clone();
    }
    wheel::expand(&mut plan)?;
    let resolved = roles::read(&plan)?;
    if serialize {
        println!("{}", json!(resolved));
    } else {
        print!("{}", preview(&resolved));
    }
    Ok(())
}
fn compile(path: &Path) -> Result<Json> {
    let source = if path.is_dir() {
        let mut parts = Vec::new();
        for file in doc::FILES.iter() {
            let relative = file.source();
            let mut text = fs::read_to_string(path.join(relative))
                .map_err(|_| format!("Cannot open factory {relative}"))?;
            if text.len() > doc::MAX_FILE {
                return Err(format!("Settings file too large: {relative}"));
            }
            if relative == "room.json" {
                let mut doc = config::local(&text, true)?;
                for name in ["home_assistant", "denon"] {
                    wheel::remove(&mut doc, name);
                }
                check(Section::Room, &doc)?;
                text = doc.to_string();
            }
            parts.push(text);
        }
        files::assemble(&parts)?
    } else {
        settings::read(path)?
    };
    strict(&source)?;
    let (mut public, _) = Config::normalize(&source)?;
    // Label-only markers preserve offline previews without embedding pulses.
    let mut labels = Json::object();
    let mut mark = |id: &str, row: &mut Json| {
        if let Some(fields) = row.as_object_mut() {
            for (name, value) in fields.iter_mut() {
                if value["ir"].contains("timings_us") {
                    labels[id][name] = value["label"].clone();
                    *value = "none".into();
                }
            }
        }
    };
    let home = &mut public["pages"]["home"];
    mark("", home);
    if let Some(by_scene) = home.get_mut("by_scene").and_then(Json::as_object_mut) {
        for (id, row) in by_scene {
            mark(id, row);
        }
    }
    Ok(json!({"wheel":public,"ir_labels":labels}))
}
fn show(path: &str, before: Option<&Json>, after: Option<&Json>) -> bool {
    if before == after {
        return false;
    }
    if let (Some(old), Some(next)) = (before, after) {
        if let (Some(a), Some(b)) = (old.as_object(), next.as_object()) {
            let mut changed = false;
            for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                let name = k.replace('~', "~0").replace('/', "~1");
                changed |= show(&format!("{path}/{name}"), a.get(k), b.get(k));
            }
            return changed;
        }
        if let (Some(a), Some(b)) = (old.as_array(), next.as_array()) {
            let mut changed = false;
            for i in 0..a.len().max(b.len()) {
                changed |= show(&format!("{path}/{i}"), a.get(i), b.get(i));
            }
            return changed;
        }
    }
    let value = |v: Option<&Json>| match v {
        None => "(unset)".into(),
        Some(v)
            if path.starts_with("/scenes/")
                && path.ends_with("/input")
                && avr_control::Input::from_source(v.text()).is_none() =>
        {
            "(custom input)".into()
        }
        Some(v)
            if path.starts_with("/scenes/")
                && v.contains("input")
                && avr_control::Input::from_source(v["input"].text()).is_none() =>
        {
            let mut safe = v.clone();
            safe.set("input", "(custom input)");
            safe.to_string()
        }
        Some(v) => v.to_string(),
    };
    println!("{path}   {} -> {}", value(before), value(after));
    true
}
fn hide(value: &mut Json, prior: Option<&Json>) {
    if value["ir"].contains("timings_us") {
        *value = if prior.is_some_and(|v| v != value) {
            "(new private IR)"
        } else {
            "(private IR)"
        }
        .into();
    } else if let Some(map) = value.as_object_mut() {
        for (key, child) in map {
            hide(child, prior.map(|v| &v[key]));
        }
    }
}
fn update(requested: &Json, action: Action, save: bool) -> Result<()> {
    let current = if action == Action::Defaults || !Path::new(LOCAL).exists() {
        settings::wheel(LOCAL)?
    } else {
        settings::read(LOCAL)?
    };
    let (next, mut before) = settings::prepare(&current, requested, action)?;
    if action != Action::Defaults
        && requested.contains("volume_ceiling_db")
        && requested["volume_ceiling_db"] != next["volume_ceiling_db"]
    {
        println!("Ignoring the layout's volume ceiling. Set a live limit in Denon setup.");
    }
    let (mut candidate, _) = Config::normalize(&next)?;
    if let Some(old) = before.as_ref() {
        hide(&mut candidate["pages"]["home"], Some(&old["pages"]["home"]));
        let mut old = old.clone();
        hide(&mut old["pages"]["home"], None);
        if !show("", Some(&old), Some(&candidate)) {
            println!("No scene changes.");
            return Ok(());
        }
    } else {
        let mut preview = wheel::shareable(&next)?;
        hide(&mut candidate["pages"]["home"], Some(&Json::Null));
        preview["pages"]["home"] = candidate["pages"]["home"].take();
        println!("Set all simulator fields. No usable prior scenes to back up.\n{preview:#}");
    }
    if !save {
        println!("Preview only. Add --save to write config.local.json.");
        return Ok(());
    }
    if action == Action::Restore {
        before = None;
    }
    settings::write(Path::new(""), &next, before)?;
    println!("Saved config.local.json. Restart the simulator to use it.");
    Ok(())
}
fn run(args: &[String]) -> Result<()> {
    let Some((cmd, rest)) = args.split_first() else {
        return Err(USAGE.into());
    };
    match (cmd.as_str(), rest) {
        ("--help", []) => println!("{USAGE}"),
        ("links", paths) if paths.len() <= 2 => {
            let path = paths.first().map_or(LOCAL, String::as_str);
            if !paths.is_empty() && !Path::new(path).exists() {
                return Err("Cannot open the requested configuration.".into());
            }
            let wheel = settings::wheel(path)?;
            if let Some(other) = paths.get(1) {
                links(&wheel, &settings::read(other)?)?;
            } else {
                links(&wheel, &wheel)?;
            }
        }
        ("switches", [path]) => switches(path, false)?,
        ("switches", [path, flag]) if flag == "--json" => switches(path, true)?,
        ("compile-dial", [path]) => println!("{}", compile(Path::new(path))?),
        ("defaults", []) => println!("{:#}", files::factory().wheel),
        ("export" | "check", args) if args.len() <= 1 => {
            let doc = match args.first() {
                Some(path) => settings::read(path)?,
                None => settings::wheel(LOCAL)?,
            };
            if cmd == "export" {
                println!("{:#}", wheel::shareable(&doc)?);
            } else {
                settings::parse(&doc)?;
                println!("Valid simulator settings, version {}.", doc["version"]);
            }
        }
        ("apply" | "restore" | "restore-defaults", args) => {
            let (save, paths) = match args.split_last() {
                Some((s, rest)) if s == "--save" => (true, rest),
                _ => (false, args),
            };
            match (cmd.as_str(), paths) {
                ("restore-defaults", []) => {
                    update(&files::factory().wheel, Action::Defaults, save)?
                }
                ("restore", []) => {
                    if !Path::new(PREVIOUS).exists() {
                        return Err("No config.previous.local.json to restore.".into());
                    }
                    update(&settings::read(PREVIOUS)?, Action::Restore, save)?;
                }
                ("apply", [path]) => update(&settings::read(path)?, Action::Apply, save)?,
                _ => return Err(USAGE.into()),
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

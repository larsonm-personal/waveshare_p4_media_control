use super::validation::{check, inspect, validate};
use crate::prelude::*;
use puck_dial::model::{Key, Settings, Theme};
use puck_policy::documents::{Section, Writer, profile};

pub fn display(value: &Json, timers: bool) -> Result<Settings> {
    check(
        if timers {
            Section::Timers
        } else {
            Section::Options
        },
        value,
    )?;
    let mut s = Settings::default();
    if timers && value.contains("dark_after_seconds") {
        s.dark_after = value["dark_after_seconds"].as_u64().unwrap() * 1000;
        s.sleep_after = value["deep_sleep_after_minutes"].as_u64().unwrap() * 60_000;
    }
    for (key, dest) in [
        ("elapsed_time", &mut s.elapsed),
        ("volume_ring", &mut s.volume_ring),
        ("show_audio", &mut s.show_audio),
        ("show_video", &mut s.show_video),
    ] {
        if let Some(b) = value[key].as_bool() {
            *dest = b;
        }
    }
    if let Some(pixels) = value["remote_min_button_px"].as_i64() {
        s.remote_min_button_px = pixels as i32;
    }
    let style = &value["theme"];
    let t = &mut s.theme;
    let rgb =
        |k: &str| u32::from_str_radix(style["colors"][k].as_str()?.strip_prefix('#')?, 16).ok();
    for (k, d) in [
        ("text", &mut t.text),
        ("secondary", &mut t.secondary),
        ("accent", &mut t.accent),
        ("warning", &mut t.warning),
    ] {
        if let Some(v) = rgb(k) {
            *d = v;
        }
    }
    for (k, d) in [
        ("background", &mut t.background),
        ("button", &mut t.button),
        ("highlight", &mut t.highlight),
        ("track", &mut t.track),
        ("on_accent", &mut t.on_accent),
        ("border", &mut t.border),
    ] {
        if let Some(v) = rgb(k) {
            *d = Some(v);
        }
    }
    for (src, dst) in [
        (&style["fonts"]["label"], &mut t.label_size),
        (&style["fonts"]["scene"], &mut t.scene_size),
        (&style["fonts"]["readout"], &mut t.readout_size),
        (&style["button_radius"], &mut t.button_radius),
        (&style["progress_height"], &mut t.progress_height),
    ] {
        if let Some(n) = src.as_i64() {
            *dst = n as i32;
        }
    }
    Ok(s)
}
pub fn theme(t: Theme) -> Json {
    let mut colors = Json::object();
    for (k, v) in [
        ("text", Some(t.text)),
        ("secondary", Some(t.secondary)),
        ("accent", Some(t.accent)),
        ("warning", Some(t.warning)),
        ("background", t.background),
        ("button", t.button),
        ("highlight", t.highlight),
        ("track", t.track),
        ("on_accent", t.on_accent),
        ("border", t.border),
    ] {
        if let Some(rgb) = v {
            colors.set(k, format!("#{rgb:06X}"));
        }
    }
    json!({"colors":colors,"fonts":{"label":t.label_size,"scene":t.scene_size,"readout":t.readout_size},"button_radius":t.button_radius,"progress_height":t.progress_height})
}
fn units(s: &Settings) -> (u64, u64, bool, bool, bool, bool, i32) {
    (
        s.dark_after / 1000,
        s.sleep_after / 60000,
        s.elapsed,
        s.volume_ring,
        s.show_audio,
        s.show_video,
        s.remote_min_button_px,
    )
}
pub fn same(first: &Settings, second: &Settings) -> bool {
    units(first) == units(second)
}
pub fn write(s: &Settings) -> Json {
    let (dark, sleep, elapsed, ring, audio, video, pixels) = units(s);
    json!({"dark_after_seconds":dark,"deep_sleep_after_minutes":sleep,"elapsed_time":elapsed,"volume_ring":ring,
        "show_audio":audio,"show_video":video,"remote_min_button_px":pixels})
}
/// A name read from a handset catalog must also fit a saved IR assignment.
pub fn learned_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 64
        || name.starts_with(' ')
        || name.ends_with(' ')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _.-".contains(&b))
    {
        return Err("Expected a short learned command or device name".into());
    }
    Ok(())
}
pub fn emitter(ir: &Json) -> Result<()> {
    assignments(ir)?;
    let entity = ir["destination"].text();
    if entity.len() > 128
        || !entity.split_once('.').is_some_and(|(domain, id)| {
            matches!(domain, "infrared" | "remote")
                && !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        })
    {
        return Err("Choose a Home Assistant remote or infrared emitter".into());
    }
    Ok(())
}
fn assignments(ir: &Json) -> Result<()> {
    if !ir.is_object()
        || ir
            .fields()
            .any(|(n, _)| !matches!(n, "destination" | "device" | "commands"))
    {
        return Err("Unknown IR setting".into());
    }
    learned_name(ir["device"].text())?;
    let commands = ir["commands"]
        .as_object()
        .filter(|v| v.len() <= puck_dial::regions::MAX_REGIONS)
        .ok_or("Expected IR button assignments")?;
    for (key, name) in commands {
        if !puck_policy::bindings::identifier(key) {
            return Err("Invalid button ID".into());
        }
        learned_name(name.text())?;
    }
    Ok(())
}
/// The recorder is confined to simulated handsets. It is deliberately
/// outside both HA entity domains and unavailable to Roku or scene actions.
pub const RECORDER: &str = "practice.recorder";

#[cfg(feature = "ir-practice")]
fn practice_route(role: &str, route: &Json) -> Result<()> {
    if !matches!(role, "tv" | "shield") || route["device"] != role {
        return Err("Choose the tested appliance".into());
    }
    assignments(route)?;
    for (_, command) in route["commands"].fields() {
        let token = command.text();
        if token.len() != 48 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Choose a tested button".into());
        }
    }
    Ok(())
}
pub fn choices(
    selections: &Json,
    catalog: Option<&profile::Profile>,
) -> Result<Vec<profile::ButtonEdit>> {
    if !selections.is_object() {
        return Err("Expected an object".into());
    }
    let mut doc = Json::object();
    for (name, choice) in selections.fields() {
        if !choice.is_object() {
            return Err("Expected an object".into());
        }
        let mut entry = Json::object();
        for (key, value) in choice.fields() {
            if key == "ir" {
                #[cfg(feature = "ir-practice")]
                if value["destination"] == RECORDER {
                    practice_route(name, value)?;
                    entry.set(key, true);
                    continue;
                }
                emitter(value)?;
                entry.set(key, true);
            } else {
                entry[key] = value.clone();
            }
        }
        doc[name] = entry;
    }
    inspect(&doc, |input| {
        let mut buf = [0; 512];
        let mut writer = Writer::new(&mut buf);
        let r = writer.profile(input, catalog);
        validate(&writer, r)
    })
}
pub fn remotes(doc: &Json) -> Result<()> {
    if let Some(selected) = doc.get("remotes") {
        choices(selected, None)?;
    }
    if let Some(ir) = doc.get("roku_ir") {
        emitter(ir)?;
        for (name, _) in ir["commands"].fields() {
            if Key::command_key(name).navigation().is_none() {
                return Err(format!("Unknown Roku navigation key: {name}"));
            }
        }
    }
    Ok(())
}

//! Validate factory files on the build host and compile approved buttons
//! into Rust data. Only the user's edits need a JSON decoder on the puck.
#[path = "../src/config/setup/kinds.rs"]
mod kinds;
use kinds::{Action, Id};
use puck_policy::documents::setup::{Button, Layout, Rect};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write};

type Screen = (Id, &'static str, i32, i32, &'static [Action]);
const SCREENS: &[Screen] = &[
    (
        Id::Menu,
        "menu",
        -77,
        233,
        &[Action::Lan, Action::Usb, Action::Drive, Action::Room],
    ),
    (Id::SigningIn, "signingIn", 35, 233, &[Action::Cancel]),
    (
        Id::Login,
        "login",
        32,
        233,
        &[Action::Details, Action::Cancel],
    ),
    (
        Id::Certificate,
        "certificate",
        30,
        156,
        &[Action::Details, Action::Cancel],
    ),
    (
        Id::Sharing,
        "sharing",
        -22,
        233,
        &[Action::Control, Action::Share, Action::Cancel],
    ),
    (Id::Transfer, "transfer", 68, 233, &[Action::Cancel]),
    (Id::Failed, "failed", 48, 233, &[Action::Back]),
    (
        Id::Review,
        "review",
        78,
        233,
        &[Action::Details, Action::Cancel, Action::Approve],
    ),
    (Id::Details, "details", 92, 233, &[Action::Details]),
    (
        Id::Settings,
        "settings",
        83,
        233,
        &[Action::Cancel, Action::Approve],
    ),
    (
        Id::Wifi,
        "wifi",
        80,
        233,
        &[Action::Cancel, Action::Approve],
    ),
    (
        Id::Forget,
        "forget",
        40,
        233,
        &[Action::Cancel, Action::Approve],
    ),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    action: Action,
    label: String,
    center: [i32; 2],
    size: [i32; 2],
}

pub fn compile(input: &BTreeMap<String, String>) -> Result<String, String> {
    for file in input.keys() {
        if !SCREENS.iter().any(|(_, name, ..)| *name == file) {
            return Err(format!("Unknown maintenance screen {file}"));
        }
    }
    let mut layout = Layout::default();
    let mut output = String::from("Layout(vec![\n");
    for (index, &(id, name, top, bottom, actions)) in SCREENS.iter().enumerate() {
        assert_eq!(id as usize, index, "layout index for {name}");
        let raw = input
            .get(name)
            .ok_or_else(|| format!("Missing maintenance screen {name}"))?;
        let buttons: Vec<Entry> =
            serde_json::from_str(raw).map_err(|err| format!("{name}: {err}"))?;
        let stem = format!("pages/setup/{name}");
        writeln!(output,"Page{{ id:Id::{id:?},name:{name:?},live:\"{stem}.jsonc\",example:\"{stem}.template.jsonc\",top:{top},bottom:{bottom},buttons:vec![").unwrap();
        let mut remaining = actions.to_vec();
        for Entry {
            action,
            label,
            center: [x, y],
            size: [width, height],
        } in buttons
        {
            let key = action.key();
            let pos = remaining
                .iter()
                .position(|a| *a == action)
                .ok_or_else(|| format!("Unknown or repeated action {key} in {name}"))?;
            remaining.remove(pos);
            if label.trim().is_empty() || !label.bytes().all(|b| (32..=126).contains(&b)) {
                return Err(format!("Expected a printable ASCII label in {name}"));
            }
            let bounds = Rect {
                x,
                y,
                width,
                height,
            };
            let item = Button {
                key,
                caption: &label,
                bounds,
                page: id as u32,
                top,
                bottom,
                guard: id.guard(action),
            };
            layout
                .add(item)
                .map_err(|_| format!("Invalid geometry in {name} for {key}"))?;
            writeln!(output,"Button{{action:Action::{action:?},label:{label:?},rect:Rect{{x:{x},y:{y},width:{width},height:{height}}}}},").unwrap();
        }
        if let Some(missing) = remaining.first() {
            return Err(format!("Missing action {} in {name}", missing.key()));
        }
        output.push_str("]},\n");
    }
    layout
        .finish()
        .map_err(|_| "Keep Back and Install separate".to_string())?;
    output.push_str("])\n");
    Ok(output)
}

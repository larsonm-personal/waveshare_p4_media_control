use super::{files::factory, pages::choices, roles::Roles, wheel::select};
use crate::prelude::*;
use media_clients::denon::{Compression, Power, Reading};
use puck_policy::{documents::LEVELS, model::HOME_SLOTS, scene};

#[derive(Default)]
pub struct Devices<'a> {
    pub denon: bool,
    pub shield: bool,
    pub receiver: Option<&'a Reading>,
    pub playback: bool,
    pub navigation: bool,
    pub outlets: &'a [scene::Power],
    pub lighting: Option<&'a BTreeSet<String>>,
}
pub fn describe_denon(configured: bool, reading: Option<&Reading>) -> Json {
    let mut result = json!({"name":"Denon","configured":configured});
    let reason = match (configured, reading) {
        (false, _) => Some("No receiver paired"),
        (_, None) => Some("No current receiver data"),
        (_, Some(r)) if r.zone.power != Power::On => Some("Receiver in standby"),
        _ => None,
    };
    result["mute"] = match (reason, reading.and_then(|r| r.zone.muted)) {
        (None, Some(muted)) => json!({"current":if muted{"Muted"}else{"Unmuted"}}),
        _ => json!({"blocked":reason.unwrap_or("Mute state unavailable")}),
    };
    let mut c = json!({"name":"Dynamic Compression","chooseLabel":"DRC"});
    if reason.is_none()
        && let Some(level) = reading.and_then(|r| r.signal.as_ref()?.compression)
    {
        c.set("current", level.label());
    }
    for (name, level) in std::iter::once(("choose", None)).chain(
        LEVELS
            .iter()
            .copied()
            .zip(Compression::ALL.iter().copied().map(Some)),
    ) {
        if let Some(block) = reason.or_else(|| reading?.compression_block(level)) {
            c["blocked"][name] = block.into();
        }
    }
    result["compression"] = c;
    result
}
pub fn editor(pages: Json, scenes: &Json, roles: &Roles, devices: Devices<'_>) -> Json {
    let ids = scenes
        .entries()
        .iter()
        .map(|item| item["id"].text())
        .collect::<Vec<_>>();
    let mut options = choices(&ids);
    let mut menu = Json::object();
    menu["denon"] = describe_denon(devices.denon, devices.receiver);
    let targets = roles
        .switches
        .iter()
        .enumerate()
        .filter(|(_, role)| !role.guarded)
        .map(|(i, role)| {
            let state = match devices.outlets.get(i) {
                Some(scene::Power::On) => "On",
                Some(scene::Power::Off) => "Off",
                _ => "Unavailable",
            };
            json!({"id":role.id,"label":role.label,"state":state})
        })
        .collect::<Vec<_>>();
    let mut add = |value: Json| {
        for name in HOME_SLOTS {
            options["home"][name]
                .as_array_mut()
                .unwrap()
                .push(value.clone());
        }
    };
    if !targets.is_empty() {
        menu["home_assistant"] =
            json!({"name":"Home Assistant","switch":{"name":"Power","targets":targets}});
        for value in ["on", "off"] {
            add(json!({"device":"home_assistant","action":"switch","value":value}));
        }
    }
    if !roles.lighting.is_empty() {
        let targets=roles.lighting.iter().map(|(role,label)|json!({"id":role,"label":label,"linked":devices.lighting.is_some_and(|s|s.contains(role))})).collect::<Vec<_>>();
        menu["home_assistant"]["name"] = "Home Assistant".into();
        menu["home_assistant"]["activate_scene"] =
            json!({"name":"Activate lighting scene","targets":targets});
        add(json!({"device":"home_assistant","action":"activate_scene"}));
    }
    menu["player"] = json!({"name":if devices.shield{"Player / Shield"}else{"Player"},"playback":devices.playback,"navigation":devices.navigation});
    let mut result = Json::object();
    result["pages"] = pages;
    result["defaults"] = factory().wheel["pages"].clone();
    result["choices"] = options;
    result["devices"] = menu;
    result["labels"] = Json::Array(
        scenes
            .entries()
            .iter()
            .map(|s| select(s, &["id", "label"]))
            .collect(),
    );
    result
}
// A JavaScript client sends an integral limit such as -30.0 back as
// -30. Only the numeric encoding may change across that round trip.
pub fn same_ceiling(a: &Json, b: &Json) -> bool {
    a == b || matches!((a.as_f64(),b.as_f64()),(Some(x),Some(y)) if x==y)
}
pub fn matches_receiver(current: &Json, previous: &Json) -> bool {
    let (Some(a), Some(b)) = (current.as_object(), previous.as_object()) else {
        return false;
    };
    a.len() == 3
        && b.len() == 3
        && a.get("host") == b.get("host")
        && a.get("model") == b.get("model")
        && matches!((a.get("db"),b.get("db")),(Some(x),Some(y)) if same_ceiling(x,y))
}
#[cfg(test)]
#[test]
fn volume_form_survives_a_browser_round_trip() {
    let current = json!({"host":"192.0.2.4","model":"AVR","db":-30.0});
    let mut previous = current.clone();
    previous["db"] = json!(-30);
    assert!(matches_receiver(&current, &previous));
    for wrong in [json!(-30.5), json!(null), json!("-30")] {
        previous["db"] = wrong;
        assert!(!matches_receiver(&current, &previous));
    }
    previous["db"] = json!(-30);
    previous["host"] = json!("192.0.2.5");
    assert!(!matches_receiver(&current, &previous));
    assert!(!matches_receiver(&Json::Null, &Json::Null));
}

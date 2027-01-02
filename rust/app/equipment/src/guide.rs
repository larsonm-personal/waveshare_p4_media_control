//! Read-only setup checks. The guide describes an observed room, without
//! opening a socket or constructing any device orders.
use crate::prelude::*;
use puck_config::Config;
use puck_policy::scene::Power;
use puck_profiles::Endpoint;

/// A saved address can be outside the current subnet. A subscribed
/// worker may still be waiting for its first usable observation.
#[derive(Default)]
pub struct Connection {
    pub saved: bool,
    pub linked: bool,
    pub blocked: bool,
}

pub fn health(peer: Endpoint, link: Connection, watching: bool, readings: &Json) -> &'static str {
    let value = &readings[peer.key()];
    if link.blocked {
        "blocked"
    } else if !link.linked {
        if link.saved { "network" } else { "missing" }
    } else if !watching {
        "paused"
    } else if value.contains("error")
        || peer == Endpoint::Assistant
            && readings.contains("home_assistant_notice")
            && readings["ir_ready"] != true
    {
        "unavailable"
    } else if value["stale"] == true || readings["expired_inputs"][peer.key()] == true {
        "stale"
    } else if value.is_null() && !(peer == Endpoint::Assistant && readings["ir_ready"] == true) {
        "waiting"
    } else {
        "reporting"
    }
}

#[derive(Default)]
struct Use {
    required: bool,
    optional: bool,
    guard: bool,
}

/// Setup diagnostics use the individual reply, even if its state has not
/// changed. A targeted read of a different role must not renew this age.
pub fn channel_timing(sample: &crate::Sample, source: u32, slot: usize, at: u64) -> Option<Json> {
    let crate::Snapshot::Assistant(ha) = &sample.snapshot else {
        return None;
    };
    let index = ha
        .switches
        .binary_search_by_key(&slot, |o| o.slot as usize)
        .ok()?;
    let reading = ha.switches[index];
    if ha.paused || reading.current(u64::from(source), at) == Power::Unknown {
        return None;
    }
    Some(json!({
        "age_ms": at - reading.received,
        "read_ms": reading.received - reading.started
    }))
}

/// A single unavailable switch does not invalidate other current readings.
/// Only report a switch value when its subscription and role still match.
pub fn switch_states(
    config: &Config,
    bound: &[bool],
    devices: &Json,
    readings: &Json,
) -> Vec<&'static str> {
    let mut states = Vec::with_capacity(config.switches().len());
    for (slot, role) in config.switches().iter().enumerate() {
        let state = if bound.get(slot) != Some(&true) {
            if devices["home_assistant"] == "blocked" {
                "blocked"
            } else {
                "unassigned"
            }
        } else if devices["home_assistant"] != "reporting" {
            "unavailable"
        } else {
            match readings["home_assistant"][&role.id]["state"].text() {
                "on" => "on",
                "off" => "off",
                _ => "unavailable",
            }
        };
        states.push(state);
    }
    states
}

/// Resolve switch assignments by role and position, just like the live
/// scene runner. Do not expose entity names, credentials or addresses.
pub fn assignments(
    config: &Config,
    bound: &[bool],
    devices: &Json,
    readings: &Json,
    tv_power: bool,
) -> Json {
    let mut uses: Vec<Use> = (0..config.switches().len())
        .map(|_| Use::default())
        .collect();
    let states = switch_states(config, bound, devices, readings);
    for task in &config.plan.before_power_change {
        if let Some(usage) = uses.get_mut(task.slot) {
            usage.guard = true;
        }
    }
    let mut scenes = Vec::new();
    for (index, scene) in config.targets.iter().enumerate() {
        // These are the preconditions in policy::scene::Links::problem.
        let receiver = scene.receiver != Power::Unknown || !scene.input.is_empty();
        let tv = scene.tv != Power::Unknown || !scene.tv_input.is_empty();
        let mut required = Vec::new();
        let mut optional = Vec::new();
        for task in scene
            .switches
            .before
            .iter()
            .chain(&scene.switches.after_route)
        {
            if let Some(usage) = uses.get_mut(task.slot) {
                if task.required {
                    usage.required = true;
                } else {
                    usage.optional = true;
                }
            }
            if matches!(states.get(task.slot).copied(), Some("on" | "off")) {
                continue;
            }
            let list = if task.required {
                &mut required
            } else {
                &mut optional
            };
            if !list.contains(&task.slot) {
                list.push(task.slot);
            }
        }
        let tv_action = if tv_power || devices["tv"] != "reporting" {
            ""
        } else {
            match (scene.tv, readings["tv"]["on"].as_bool()) {
                (Power::On, Some(false)) => "on",
                (Power::Off, Some(true)) => "off",
                (Power::On | Power::Off, None) => "unknown",
                _ => "",
            }
        };
        scenes.push(
            json!({"inputRow":index.checked_sub(1),"label":scene.label, "input":scene.input, "tvInput":scene.tv_input,
            "receiver":receiver && devices["denon"]!="reporting",
            "tv":tv && devices["tv"]!="reporting", "tvPower":tv_action,
            "required":required, "optional":optional}),
        );
    }
    let switches = config
        .switches()
        .iter()
        .zip(uses)
        .zip(states)
        .map(|((role, usage), state)| {
            json!({"label":role.label, "state":state,
            "required":usage.required, "optional":usage.optional, "guard":usage.guard})
        })
        .collect::<Vec<_>>();
    json!({"scenes":scenes,"switches":switches})
}
#[cfg(test)]
mod tests {
    use super::*;
    use puck_config::{
        SceneTarget, files,
        roles::{Switch, Target},
    };

    #[test]
    fn a_saved_address_is_not_a_fresh_reading() {
        let saved = || Connection {
            saved: true,
            ..Default::default()
        };
        let active = || Connection {
            linked: true,
            ..saved()
        };
        let status = |c, watch, r| health(Endpoint::Denon, c, watch, &r);
        let reading = json!({"denon":{"on":false}});
        assert_eq!(status(Default::default(), true, reading.clone()), "missing");
        assert_eq!(status(saved(), true, reading.clone()), "network");
        assert_eq!(status(active(), false, reading.clone()), "paused");
        assert_eq!(status(active(), true, Json::Null), "waiting");
        assert_eq!(
            status(active(), true, json!({"denon":{"stale":true}})),
            "stale"
        );
        assert_eq!(
            status(active(), true, json!({"denon":{"error":"unavailable"}})),
            "unavailable"
        );
        assert_eq!(status(active(), true, reading), "reporting");
        assert_eq!(
            health(
                Endpoint::Assistant,
                Connection {
                    blocked: true,
                    ..saved()
                },
                true,
                &Json::Null
            ),
            "blocked"
        );
    }

    #[test]
    fn saved_channel_times_follow_the_active_slot_and_its_own_read_deadline() {
        use puck_policy::{assistant::Observation, scene::MAX_AGE};

        let mut sample = crate::Sample::default();
        for (slot, started, received) in [(0, 100, 130), (2, 200, 650)] {
            sample.assistant_mut().record(Observation {
                source: 7,
                slot,
                started,
                received,
                power: Power::Off,
            });
        }
        assert_eq!(
            channel_timing(&sample, 7, 0, 700),
            Some(json!({"age_ms":570,"read_ms":30}))
        );
        assert_eq!(
            channel_timing(&sample, 7, 2, 700),
            Some(json!({"age_ms":50,"read_ms":450}))
        );
        assert!(channel_timing(&sample, 7, 1, 700).is_none());
        assert!(channel_timing(&sample, 7, 2, 649).is_none());
        assert!(channel_timing(&sample, 8, 2, 700).is_none());
        assert!(channel_timing(&sample, 7, 0, 100 + MAX_AGE).is_none());
        assert!(channel_timing(&sample, 7, 2, 100 + MAX_AGE).is_some());
        sample.assistant_mut().paused = true;
        assert!(channel_timing(&sample, 7, 2, 700).is_none());
    }

    #[test]
    fn a_conditional_guard_is_not_a_required_startup_step() {
        let mut config = (*files::factory().model).clone();
        let plan = &mut config.plan;
        plan.roles.switches = ["rack", "fan", "desk"]
            .map(|name| Switch {
                id: name.into(),
                label: name.into(),
                guarded: false,
            })
            .to_vec();
        let task = |slot, required| Target {
            slot,
            required,
            ..Default::default()
        };
        plan.before_power_change = vec![task(2, true)];
        let mut scene = SceneTarget {
            input: "SAT/CBL".into(),
            tv: Power::On,
            ..Default::default()
        };
        scene.switches.before = vec![task(0, true), task(1, false)];
        scene.switches.after_route = vec![task(0, true)];
        config.targets = vec![scene, SceneTarget::default()];
        let result = assignments(&config, &[], &Json::Null, &Json::Null, false);
        let a = &result["scenes"][0];
        assert_eq!(a["receiver"], true);
        assert_eq!(a["tv"], true);
        assert_eq!(a["required"], json!([0]));
        assert_eq!(a["optional"], json!([1]));
        assert_eq!(result["switches"][2]["required"], false);
        assert_eq!(result["switches"][2]["guard"], true);
        assert_eq!(result["scenes"][1]["receiver"], false);
        let devices = json!({"tv":"reporting","denon":"reporting","home_assistant":"reporting"});
        let readings = json!({"tv":{"on":false},"home_assistant":{"rack":{"state":"off"},"fan":{"state":"unavailable"}}});
        let mut readings = readings;
        readings["home_assistant_notice"] = json!("Check unavailable switches.");
        let assistant = |r: &Json| {
            health(
                Endpoint::Assistant,
                Connection {
                    saved: true,
                    linked: true,
                    blocked: false,
                },
                true,
                r,
            )
        };
        assert_eq!(assistant(&readings), "unavailable");
        readings["ir_ready"] = json!(true);
        assert_eq!(assistant(&readings), "reporting");
        let result = assignments(&config, &[true, true, false], &devices, &readings, false);
        assert_eq!(result["switches"][0]["state"], "off");
        let a = &result["scenes"][0];
        assert_eq!(a["tvPower"], "on");
        assert_eq!(a["required"], json!([]));
        assert_eq!(a["optional"], json!([1]));
        assert_eq!(result["switches"][1]["state"], "unavailable");
        assert_eq!(result["switches"][2]["state"], "unassigned");
    }
}

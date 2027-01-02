//! The observer uses the same projection in the device task and here.
//! A time update cannot conceal a change to the controls or a source.
use json_values::{Json, JsonExt, json};
use player_clients::{android, cast, webos};
use puck_config::files::factory;
use puck_equipment::{DeviceReports, Sample, Snapshot, recovery::Health};
use puck_policy::{assistant::Observation, room::Quality, scene::Power};
use puck_profiles::Endpoint::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn playing(position_ms: u32) -> cast::Reading {
    cast::Reading {
        playback: Some(cast::Playback {
            state: "PLAYING",
            position_ms: Some(position_ms),
            duration_ms: Some(80000),
            live: false,
            codecs: "aac".to_owned(),
            captions: None,
        }),
        ..Default::default()
    }
}

fn media(r: cast::Reading) -> Sample {
    Sample {
        sampled: 4,
        snapshot: Snapshot::Cast(Arc::new(r)),
        ..Default::default()
    }
}

#[test]
fn only_a_cast_position_change_can_leave_controls_untouched() {
    let mut reports = DeviceReports::default();
    let q = Quality {
        cast: true,
        shield: true,
        ..Default::default()
    };
    let mut step = |position, app: &str, features| {
        let cast = media(playing(position));
        let mut shield = Sample::default();
        shield.shield(
            &android::Reading {
                app: app.into(),
                on: Some(true),
                features,
                revision: 7,
                ..Default::default()
            },
            true,
            4,
        );
        reports.update(&q, &[], |id| match id {
            Cast => Some(&cast),
            Shield => Some(&shield),
            _ => None,
        })
    };
    let first = step(0, "movies", 0);
    assert!(first.values && first.keys && first.shield && !first.clock_only);
    let same = step(0, "movies", 0);
    assert!(!same.values && !same.keys && !same.clock_only);
    let progress = step(1, "movies", 0);
    assert!(progress.values && progress.clock_only && !progress.keys && !progress.shield);
    let keys = step(2, "movies", 2);
    assert!(keys.values && keys.keys && !keys.clock_only && !keys.shield);
    let app = step(3, "music", 2);
    assert!(app.shield && !app.clock_only);
    assert_eq!(reports.public()["cast"]["playback"]["position_ms"], 3);
    assert_eq!(reports.for_dial().cast.unwrap().position, Some(3));
    assert_eq!(reports.shield_revision(), Some(7));
    assert!(reports.keys.shield.contains(&"select"));
    assert!(reports.for_dial().shield.buttons);
    reports.clear_cast();
    assert!(reports.for_dial().cast.is_none());
    assert!(!reports.public().contains("cast"));
}

#[test]
fn hidden_signals_and_outlets_recover_from_the_original_sample() {
    let mut reports = DeviceReports::default();
    let mut q = Quality {
        receiver: true,
        assistant: true,
        ..Default::default()
    };
    let roles = factory().model.switches();
    let role = &roles[0].id;
    use denon_client::{Power as AvrPower, Reading, Signal, Zone};
    let mut receiver = Sample::default();
    let mut poll = puck_equipment::ReceiverPoll::default();
    poll.reset("Denon");
    poll.publish(
        &mut receiver,
        Some(Reading {
            zone: Zone {
                input: "BD".into(),
                power: AvrPower::On,
                ..Default::default()
            },
            signal: Some(Signal {
                codec: "PCM".into(),
                ..Default::default()
            }),
        }),
        2,
        4,
        false,
        Some(1),
    );
    let mut assistant = Sample {
        sampled: 4,
        ..Default::default()
    };
    let account = assistant.assistant_mut();
    account.lighting = Some(Arc::from(["movie".to_string()]));
    account.switches.push(Observation {
        slot: 0,
        power: Power::Off,
        started: 3,
        received: 4,
        source: 7,
    });
    let lookup = |id| match id {
        Denon => Some(&receiver),
        Assistant => Some(&assistant),
        _ => None,
    };
    q.unavailable[0] = 1;
    reports.update(&q, roles, lookup);
    assert_eq!(reports.recovery_state(Assistant), (Health::Degraded, false));
    assert!(!reports.public()["denon"].contains("signal"));
    assert_eq!(
        reports.public()["home_assistant"][role]["state"],
        "unavailable"
    );
    q.signal = true;
    q.unavailable[0] = 0;
    let fresh = reports.update(&q, roles, lookup);
    assert_eq!(reports.recovery_state(Denon), (Health::Reporting, false));
    assert_eq!(
        reports.recovery_state(Assistant),
        (Health::Reporting, false)
    );
    assert!(fresh.values && !fresh.source && !fresh.clock_only);
    assert_eq!(reports.public()["denon"]["signal"]["codec"], "PCM");
    assert_eq!(reports.public()["home_assistant"][role]["state"], "off");
    assert_eq!(reports.public()["lighting_scenes"], json!(["movie"]));
    assert!(reports.public()["ir_ready"].enabled());

    let timeout = reports.update(&Quality::default(), roles, lookup);
    assert!(timeout.source);
    assert_eq!(reports.public()["denon"], json!({"stale":true}));
    assert!(!reports.public().contains("lighting_scenes"));
    assert!(!reports.public().contains("ir_ready"));
    let unplugged = reports.update(&q, roles, |_| None);
    assert!(unplugged.source);
    assert_eq!(reports.public(), Json::object());
}

#[test]
fn input_labels_do_not_replace_keys_but_a_different_port_does() {
    let mut reports = DeviceReports::default();
    let q = Quality {
        tv: true,
        ..Default::default()
    };
    let mut r = webos::Reading {
        on: Some(true),
        buttons: true,
        inputs: Arc::new(BTreeMap::from([("HDMI_1".into(), "TV".into())])),
        ..Default::default()
    };
    let mut tv = Sample::default();
    tv.television(Some(&r), 0, true, 4);
    reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(!tv.heartbeat);
    tv.television(Some(&r), 0, true, 5);
    assert!(tv.heartbeat);
    let old = tv.clone();
    Arc::make_mut(&mut r.inputs).insert("HDMI_1".into(), "Film".into());
    tv.television(Some(&r), 0, true, 6);
    assert!(!tv.heartbeat);
    assert_eq!(old.tv().unwrap().inputs["HDMI_1"], "TV");
    let renamed = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(!renamed.keys && !renamed.values);
    Arc::make_mut(&mut r.inputs).insert("HDMI_2".into(), "Game".into());
    tv.television(Some(&r), 0, true, 7);
    let added = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(added.keys && !added.source);
    assert_eq!(reports.keys.tv_inputs, ["HDMI_1", "HDMI_2"]);
    r.input = "HDMI_1".into();
    r.app = "com.vendor.hdmi1".into();
    tv.television(Some(&r), 1, true, 8);
    let moved = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(moved.values && moved.source && !moved.keys);
    assert_eq!(reports.public()["tv"]["input_label"], "Film");
    assert_eq!(reports.for_dial().tv.source().input, "HDMI_1");
    Arc::make_mut(&mut r.inputs).insert("HDMI_1".into(), "Cinema".into());
    tv.television(Some(&r), 1, true, 9);
    let label = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(label.values && !label.source && !label.keys);
    assert_eq!(reports.recovery_state(Tv), (Health::Reporting, false));
    tv.sampled = 0;
    let lost = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(lost.keys && lost.values && lost.source);
    assert!(reports.keys.tv_inputs.is_empty());
    assert!(reports.keys.tv.is_empty());
}

#[test]
fn unresolved_input_is_neither_a_port_nor_a_builtin_app() {
    let mut reports = DeviceReports::default();
    let q = Quality {
        tv: true,
        ..Default::default()
    };
    let mut tv = Sample::default();
    let mut reading = webos::Reading {
        on: Some(true),
        app: "shared.app".into(),
        input_unresolved: true,
        ..Default::default()
    };
    tv.television(Some(&reading), 1, true, 10);
    reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    let source = reports.for_dial().tv.source();
    assert!(!source.app && source.input.is_empty());
    let view = reports.public();
    assert_eq!(view["tv"]["app_id"], "shared.app");
    assert_eq!(view["tv"]["input_unresolved"], true);
    assert!(!view["tv"].contains("input_id"));
    assert!(!view["tv"].contains("input_label"));

    // Resolving to an internal app changes the source even if neither
    // the app ID nor the empty input ID changed.
    reading.input_unresolved = false;
    tv.television(Some(&reading), 2, true, 20);
    let change = reports.update(&q, &[], |id| (id == Tv).then_some(&tv));
    assert!(change.source && change.values);
    assert!(reports.for_dial().tv.source().app);
    assert!(!reports.public()["tv"].contains("input_unresolved"));
}

#[test]
fn changes_to_the_stream_or_transport_are_more_than_clock_ticks() {
    let q = Quality {
        cast: true,
        ..Default::default()
    };
    for change in 0..9 {
        let mut reports = DeviceReports::default();
        let start = media(playing(10));
        reports.update(&q, &[], |id| (id == Cast).then_some(&start));
        let mut r = playing(20);
        let p = r.playback.as_mut().unwrap();
        match change {
            0 => p.state = "PAUSED",
            1 => p.codecs = "mp3".into(),
            2 => p.duration_ms = Some(999),
            3 => p.position_ms = None,
            4 => p.live = true,
            5 => {
                p.captions = Some(cast::Captions {
                    listed: 2,
                    selected: Some(1),
                })
            }
            6 => r.active_input = Some(false),
            7 => r.hdmi_standby = Some(true),
            _ => r.playback = None,
        }
        let next = media(r);
        let flags = reports.update(&q, &[], |id| (id == Cast).then_some(&next));
        assert!(flags.values && !flags.clock_only, "case {change}");
        if change >= 6 {
            assert!(reports.for_dial().cast.is_none());
        }
    }
}

#[test]
fn a_stale_or_failed_shield_cannot_authorize_a_control() {
    let mut reports = DeviceReports::default();
    let mut q = Quality {
        shield: true,
        ..Default::default()
    };
    let mut s = Sample::default();
    let mut r = android::Reading {
        app: "movies".into(),
        on: Some(true),
        features: 2,
        revision: 0,
        ..Default::default()
    };
    s.shield(&r, true, 10);
    assert!(!s.heartbeat);
    let first = s.clone();
    reports.update(&q, &[], |id| (id == Shield).then_some(&s));
    assert_eq!(reports.shield_revision(), Some(0));
    assert!(reports.keys.shield.contains(&"select"));
    assert_eq!(
        reports.public()["shield"],
        json!({"model":"Shield","app_id":"movies","on":true,"buttons":true,"revision":0})
    );
    s.shield(&r, true, 20);
    assert!(s.heartbeat);
    s.shield(&r, false, 21);
    assert!(!s.heartbeat);
    q.shield = false;
    let stale = reports.update(&q, &[], |id| (id == Shield).then_some(&s));
    assert!(stale.shield && stale.values && stale.keys);
    assert_eq!(reports.shield_revision(), None);
    assert_eq!(reports.public()["shield"], json!({"stale":true}));
    assert!(reports.for_dial().shield.app.is_empty());
    assert!(!reports.for_dial().shield.buttons);
    assert!(reports.keys.shield.is_empty());
    q.shield = true;
    r.revision = 1;
    r.app = "game".into();
    s.shield(&r, true, 22);
    assert!(!s.heartbeat);
    reports.update(&q, &[], |id| (id == Shield).then_some(&s));
    assert_eq!(reports.shield_revision(), Some(1));
    assert!(matches!(first.snapshot, Snapshot::Shield(ref old) if old.app == "movies"));
    let failed = Sample {
        snapshot: Snapshot::Failed("offline"),
        sampled: 23,
        ..Default::default()
    };
    reports.update(&q, &[], |id| (id == Shield).then_some(&failed));
    assert_eq!(reports.shield_revision(), None);
    assert!(reports.keys.shield.is_empty());
    assert_eq!(reports.public()["shield"], json!({"error":"offline"}));
}

#[test]
fn recovery_counts_only_known_switch_transitions() {
    let mut reports = DeviceReports::default();
    let roles = factory().model.switches();
    let q = Quality {
        assistant: true,
        ..Default::default()
    };
    let mut sample = Sample {
        sampled: 1,
        ..Default::default()
    };
    for (power, health, changed) in [
        (Power::Off, Health::Reporting, false),
        (Power::On, Health::Reporting, true),
        (Power::On, Health::Reporting, false),
        (Power::Unknown, Health::Degraded, false),
        (Power::Off, Health::Reporting, false),
    ] {
        sample.sampled += 1;
        let at = sample.sampled;
        sample.assistant_mut().switches = vec![Observation {
            slot: 0,
            power,
            started: at,
            received: at,
            source: 7,
        }];
        reports.update(&q, roles, |id| (id == Assistant).then_some(&sample));
        assert_eq!(reports.recovery_state(Assistant), (health, changed));
    }
}

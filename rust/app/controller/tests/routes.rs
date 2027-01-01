#![cfg(feature = "recording")]
//! Independent expected results for the receiver, TV and player combinations below.
use json_values::json;
use puck_config::{SceneTarget, files::factory};
use puck_controller::live::Players;
use puck_dial::model::{Face, Scene};
use puck_policy::routing::{ALL, ARROWS};
use puck_room::TvSource;

fn scene(id: &str, input: &str, tv_input: &str, playback: Scene) -> SceneTarget {
    SceneTarget {
        id: id.into(),
        input: input.into(),
        tv_input: tv_input.into(),
        playback,
        ..Default::default()
    }
}
#[test]
fn shared_inputs_aliases_and_explicit_tv_ports() {
    let mut cfg = (*factory().model).clone();
    cfg.targets = vec![
        scene("off", "", "", Scene::Off),
        scene("one", "MPLAY", "HDMI_1", Scene::Shield),
        scene("two", "Media Player", "HDMI_2", Scene::Shield),
        scene("three", "BD", "HDMI_2", Scene::Disc),
        scene("four", "Game", "", Scene::Roku),
    ];
    let mut face = Face::default();
    let mut checks = 0;
    for second in [Scene::Shield, Scene::Phone] {
        cfg.targets[2].playback = second;
        let routes = cfg.routes();
        let mut players = Players::default();
        for name in ["", "MPLAY", "Media Player", "BD", "Game", "Mystery"] {
            for flags in 0..64 {
                let changing = flags & 1 != 0;
                let tv_off = flags & 2 != 0;
                let app = flags & 4 != 0;
                let expired = flags & 8 != 0;
                let awake = flags & 16 != 0;
                let foreground = flags & 32 != 0;
                let apps = if foreground { "player" } else { "" };
                let expired_inputs = if expired {
                    json!({"denon":true})
                } else {
                    json!({})
                };
                players.read(
                    &cfg,
                    &mut face,
                    puck_controller::recording::Recorded::new(&json!({
                        "denon":{"input":name,"on":true,"db":-40,"muted":false},
                        "tv":{"on":!tv_off},"shield":{"on":awake,"app_id":apps},
                        "ir_ready":true,"expired_inputs":expired_inputs
                    }))
                    .readings(),
                );
                for port in ["", "HDMI_1", "HDMI_2", "HDMI_3"] {
                    players.source = TvSource {
                        input: port.into(),
                        app,
                    };
                    for row in 0..=cfg.targets.len() {
                        let chosen = row.checked_sub(1).map(|n| &cfg.targets[n]);
                        // Independent expected values for this preset list. An explicit
                        // target with a port also requires its own receiver input.
                        let shared = matches!(name, "MPLAY" | "Media Player");
                        let (need, ok) = match row {
                            2 => (true, shared && port == "HDMI_1"),
                            3 => (true, shared && port == "HDMI_2"),
                            4 => (true, name == "BD" && port == "HDMI_2"),
                            _ if shared => (true, matches!(port, "HDMI_1" | "HDMI_2")),
                            _ if name == "BD" => (true, port == "HDMI_2"),
                            _ => (false, true),
                        };
                        let (active, unique) = match name {
                            _ if !ok => (Scene::Off, None),
                            "MPLAY" | "Media Player" if second == Scene::Shield => {
                                (Scene::Shield, None)
                            }
                            "BD" => (Scene::Disc, Some(3)),
                            "Game" => (Scene::Roku, Some(4)),
                            _ => (Scene::Off, None),
                        };
                        players.update(&routes, &mut face, chosen, changing, 0x102, 1);
                        assert_eq!(face.active, active, "{name} {port} {row} {flags}");
                        let actual = &players.navigation;
                        assert_eq!(actual.check_tv, need);
                        assert_eq!(actual.mismatch, !ok);
                        assert_eq!(actual.unique, unique);
                        let commands = match active {
                            _ if changing || tv_off => 0,
                            Scene::Disc => 0x102,
                            Scene::Roku => 1,
                            Scene::Shield if awake && foreground => ALL,
                            Scene::Shield if awake => ARROWS,
                            _ => 0,
                        };
                        assert_eq!(actual.commands, commands);
                        assert_eq!(
                            actual.cast,
                            active == Scene::Shield && commands == ALL && !app && !expired
                        );
                        checks += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checks, 18432);
}

#[test]
fn only_a_current_route_owns_the_timeline_and_controls() {
    use json_values::{Json, JsonExt};
    use puck_controller::{
        live::{Dial, Facts},
        recording::Recorded,
    };
    use puck_dial::model::Key;
    use puck_policy::dial::browser::Action;
    let mut dial = Dial::new(None, None);
    let mut input = json!({
        "denon":{"on":true,"input":"MPLAY","db":-40,"muted":false,"sound":"Stereo","signal":{"codec":"PCM","rate":"48 kHz","hdmi_in":"2160p","hdr_in":"HDR10"}},
        "shield":{"on":true,"app_id":"org.example.video"},
        "cast":{"playback":{"position_ms":42000,"duration_ms":120000,"state":"PAUSED","codecs":"avc1"}}
    });
    let mut now = 0;
    let mut show = |dial: &mut Dial, input: &Json| {
        now += 1000;
        let record = Recorded::new(input);
        let facts = Facts {
            now,
            readings: Some(record.readings()),
            ..Default::default()
        };
        let (frame, effects) = dial.update(&facts, false, None, None).unwrap();
        assert!(effects.action.is_none());
        let mut header = Json::object();
        frame.write(&mut header, true);
        header["nowPlaying"].clone()
    };
    let paused = show(&mut dial, &input);
    assert_eq!(paused["player"], "Shield");
    assert_eq!(paused["app"], "org.example.video");
    assert_eq!(paused["input"], "MPLAY");
    assert_eq!(paused["mode"], "Stereo");
    assert_eq!(paused["video"], "2160p HDR10");
    assert_eq!(paused["codecs"], "avc1");
    assert_eq!(paused["state"], "Paused");
    assert_eq!(paused["elapsed"], 42);
    assert!(paused["keys"].entries().iter().any(|k| k == "toggle"));
    assert!(dial.face.playback_known && !dial.face.playing);
    assert_eq!(dial.face.percentage(), Some(35));
    assert_eq!(paused, show(&mut dial, &input));
    input["cast"]["playback"]["state"] = json!("PLAYING");
    input["cast"]["playback"]["position_ms"] = json!(78000);
    assert_eq!(show(&mut dial, &input)["elapsed"], 78);
    assert!(dial.face.playing);
    input["cast"]["playback"]["position_ms"] = json!(6000);
    assert_eq!(show(&mut dial, &input)["elapsed"], 6);
    assert_eq!(dial.face.percentage(), Some(5));
    input["cast"]["playback"]["duration_ms"] = Json::Null;
    assert!(show(&mut dial, &input)["duration"].is_null());
    assert!(dial.face.progress.is_none() && dial.face.playing);
    input["cast"]["playback"]["duration_ms"] = json!(120000);
    input["cast"]["playback"]["stream_type"] = json!("LIVE");
    assert_eq!(show(&mut dial, &input)["live"], true);
    assert!(dial.face.progress.is_none());
    input["cast"]["playback"]["state"] = json!("BUFFERING");
    assert_eq!(show(&mut dial, &input)["state"], "Buffering");
    assert!(!dial.face.playback_known);
    input["cast"]["active_input"] = json!(false);
    assert!(show(&mut dial, &input)["state"].is_null());
    assert!(dial.face.progress.is_none());
    input["cast"]["active_input"] = json!(true);
    // The receiver's independent diagnostics may still be reporting
    // the previous HDMI signal while the main zone is on Bluetooth.
    for source in ["BT", "Bluetooth"] {
        input["denon"]["input"] = json!(source);
        for power in [true, false] {
            input["tv"] = json!({"on":power});
            let phone = show(&mut dial, &input);
            assert!(
                dial.face.video.is_empty(),
                "retained video: {}",
                dial.face.video
            );
            assert_eq!(phone["player"], "Phone");
            assert_eq!(phone["input"], source);
            assert!(phone["video"].is_null() && phone["state"].is_null() && phone["app"].is_null());
            assert!(phone["elapsed"].is_null() && phone["codecs"].is_null());
            assert!(phone["audio"].as_str().unwrap().contains("PCM"));
            assert_eq!(phone["keys"].entries().len(), 0);
            assert!(
                !dial.face.playback_known && !dial.face.playing && dial.face.progress.is_none()
            );
            assert!(!dial.face.controls.navigation && !dial.face.controls.playback);
        }
    }
    input["tv"] = json!({"on":true});
    input["denon"]["input"] = json!("BD");
    let disc = show(&mut dial, &input);
    assert_eq!(disc["video"], "2160p HDR10");
    assert_eq!(disc["player"], "Blu-ray");
    assert!(disc["app"].is_null() && disc["state"].is_null());
    assert_eq!(disc["keys"].entries().len(), 0);
    input["denon"]["on"] = json!(false);
    assert!(show(&mut dial, &input).is_null());
    let (_, blocked) = dial
        .update(
            &Facts {
                now: 20000,
                input: Some(Action::Playback(Key::Play)),
                ..Default::default()
            },
            false,
            None,
            None,
        )
        .unwrap();
    assert!(blocked.action.is_none());
}

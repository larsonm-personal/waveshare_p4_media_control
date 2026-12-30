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
                    1,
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

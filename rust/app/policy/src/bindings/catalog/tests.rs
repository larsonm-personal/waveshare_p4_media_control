use super::*;
use crate::routing::{Delivery::*, Mode::*};

fn one(family: Device, mode: Mode) -> Map {
    let mut map = Map::new(family, mode);
    assert!(map.add(Action::Key, "up", "Up", "up", true, true).is_some());
    map
}

#[test]
fn each_map_and_picture_belongs_to_exactly_one_installation() {
    let mut c = Catalog::default();
    let config = c.configure([false, true, false, true]).unwrap();
    assert!(!c.install(config, one(Device::Receiver, IpOnly)));
    assert!(!c.install(config, Map::new(Device::Tv, IpFirst)));
    assert!(c.install(config, one(Device::Tv, IpOnly)));
    assert!(!c.install(config, one(Device::Tv, IrOnly)));
    assert!(c.install(config, one(Device::Shield, IpFirst)));
    assert_eq!(c.count(config, Device::Tv), Some(1));
    assert_eq!(c.count(config, Device::Shield), Some(1));
    for role in [Device::Receiver, Device::Disc] {
        assert!(c.count(config, role).is_none());
    }
    let next = c.configure([false, true, false, false]).unwrap();
    assert_eq!(c.count(config, Device::Tv), None);
    assert_eq!(c.count(next, Device::Shield), None);
    assert!(!c.install(config, one(Device::Tv, IpOnly)));
    assert!(c.install(next, one(Device::Tv, IpOnly)));
    assert!(
        c.resolve(config, Device::Tv, 0, Available::default(), false)
            .is_none()
    );
    for slot in [1, 2, usize::MAX] {
        assert!(
            c.resolve(next, Device::Tv, slot, Available::default(), false)
                .is_none()
        );
    }
}

#[test]
fn override_selects_the_target_capability_not_the_physical_family() {
    let mut map = Map::new(Device::Shield, IpFirst);
    for (action, value, verb, expected) in [
        (Action::TvInput, "HDMI_3", Verb::TvInput, RequiresApi),
        (
            Action::ReceiverInput,
            "GAME",
            Verb::ReceiverInput,
            RequiresApi,
        ),
        (
            Action::ReceiverVolume,
            "volume_up",
            Verb::Louder,
            RequiresApi,
        ),
        (
            Action::ReceiverVolume,
            "volume_down",
            Verb::Quieter,
            RequiresApi,
        ),
        (Action::ReceiverVolume, "mute", Verb::Mute, RequiresApi),
        (
            Action::ReceiverCompression,
            "auto",
            Verb::Compression,
            RequiresApi,
        ),
        (Action::Key, "captions_toggle", Verb::Key, Api),
        (Action::Infrared, "", Verb::Infrared, Infrared),
        (
            Action::Unavailable,
            "Hidden by installer",
            Verb::Disabled,
            Disabled,
        ),
    ] {
        assert!(map.add(action, "x", "X", value, false, true).is_some());
        let k = map.at(map.keys.len() - 1).unwrap();
        assert_eq!(k.verb, verb);
        let own = Available {
            own: true,
            ..Default::default()
        };
        assert_eq!(k.deliver(map.family, map.mode, own, false), expected);
        let other = Available {
            receiver: true,
            input: true,
            port: true,
            compression: true,
            ..Default::default()
        };
        let expected = match action {
            Action::Infrared => Infrared,
            Action::Key => RequiresApi,
            Action::Unavailable => Disabled,
            _ => Api,
        };
        assert_eq!(k.deliver(map.family, map.mode, other, false), expected);
        assert_eq!(k.deliver(map.family, map.mode, other, true), Busy);
    }
}

#[test]
fn fallback_is_only_an_initial_choice_and_never_an_ip_retry() {
    let key = one(Device::Shield, IpFirst).at(0).unwrap();
    let allowed = Available {
        own: true,
        connected: true,
        ..Default::default()
    };
    let partial = Available {
        connected: true,
        ..Default::default()
    };
    assert_eq!(key.deliver(Device::Shield, IpFirst, allowed, false), Api);
    assert_eq!(
        key.deliver(Device::Shield, IpFirst, partial, false),
        Infrared
    );
    let unassigned = Binding::new(Device::Shield, Action::Key, "up", "up", true, false);
    assert_eq!(
        unassigned.deliver(Device::Shield, IpFirst, partial, false),
        NoApp
    );
    assert_eq!(
        unassigned.deliver(Device::Shield, IrOnly, allowed, false),
        Missing
    );
    let menu = one(Device::Receiver, IpFirst).at(0).unwrap();
    assert_eq!(
        menu.deliver(Device::Receiver, IpFirst, allowed, false),
        Infrared
    );
    assert_eq!(
        menu.deliver(
            Device::Receiver,
            IpFirst,
            Available {
                menu: true,
                ..Default::default()
            },
            false
        ),
        Api
    );
    for id in ["power", "tv_power", "mute", "quick_4", "tv_quieter"] {
        let k = Binding::new(Device::Tv, Action::Infrared, id, "", false, true);
        assert_eq!(k.deliver(Device::Tv, IpFirst, allowed, false), RequiresApi);
    }
}

#[test]
fn menu_preserves_every_position_across_assignments() {
    let mut map = Map::new(Device::Tv, IpFirst);
    for i in 0..MAX_REGIONS {
        let (action, value) = match i % 5 {
            0 => (Action::Unavailable, "Disabled"),
            1 => (Action::ReceiverInput, "GAME"),
            _ => (Action::Key, "up"),
        };
        assert!(
            map.add(action, "n", "N", value, false, i % 2 == 0)
                .is_some()
        );
    }
    let mut catalog = Catalog::default();
    let config = catalog.configure([false, true, false, false]).unwrap();
    assert!(catalog.inspect(config, Device::Tv).is_none());
    assert!(catalog.install(config, map));
    let hints = catalog.inspect(config, Device::Tv).unwrap();
    assert_eq!(hints.len(), MAX_REGIONS);
    for (index, hint) in hints.enumerate() {
        let expected = match index % 5 {
            0 => (Verb::Disabled, Disabled),
            1 => (Verb::ReceiverInput, RequiresApi),
            _ => (Verb::Key, if index % 2 == 0 { Infrared } else { Missing }),
        };
        assert_eq!(hint, expected);
        assert_eq!(
            Some(hint),
            catalog.resolve(config, Device::Tv, index, Available::default(), false)
        );
    }
    assert!(catalog.inspect(config, Device::Receiver).is_none());
    assert!(catalog.configure([false, true, false, false]).is_some());
    assert!(catalog.inspect(config, Device::Tv).is_none());
}

#[test]
fn a_player_alias_must_be_the_original_visible_key() {
    let mut map = one(Device::Disc, IrOnly);
    assert!(
        map.add(Action::Key, "home", "H", "top_menu", false, true)
            .is_some()
    );
    assert!(
        map.add(Action::Key, "play", "Play", "play", false, true)
            .is_some()
    );
    assert_eq!(map.at(0).unwrap().verb, Verb::Player);
    assert_eq!(map.at(1).unwrap().verb, Verb::Key);
    assert_eq!(map.at(2).unwrap().verb, Verb::Key);
    while map.keys.len() < MAX_REGIONS {
        assert!(
            map.add(
                Action::Unavailable,
                "id",
                "Not active",
                "Disabled",
                false,
                false
            )
            .is_some()
        );
    }
    assert!(
        map.add(Action::Key, "last", "Too many", "up", false, false)
            .is_none()
    );
    assert_eq!(map.at(MAX_REGIONS - 1).unwrap().verb, Verb::Disabled);
}

#[test]
fn player_projection_only_contains_visible_assigned_disc_aliases() {
    use puck_dial::model::Key;
    for mode in [IpOnly, IpFirst, IrOnly] {
        let mut map = Map::new(Device::Disc, mode);
        let up = if mode == IpOnly {
            0
        } else {
            Key::NavUp.player_bit()
        };
        assert_eq!(map.add(Action::Key, "up", "U", "up", false, true), Some(up));
        for (id, value, assigned) in [
            ("home", "top_menu", true),
            ("play", "play", true),
            ("pause", "pause", false),
            ("disc_menu", "disc_menu", true),
        ] {
            assert_eq!(
                map.add(Action::Key, id, "K", value, false, assigned),
                Some(0)
            );
        }
        assert_eq!(
            map.add(Action::Unavailable, "next", "N", "Disabled", false, true),
            Some(0)
        );
        assert_eq!(
            map.add(Action::Infrared, "down", "D", "", false, true),
            Some(0)
        );
        assert_eq!(
            map.add(Action::Key, "bad", "B", "invalid", false, true),
            None
        );
        assert_eq!(map.keys.len(), 7);
    }
}

#[test]
fn transport_stays_with_the_correct_button_in_a_full_map() {
    let mut map = Map::new(Device::Tv, IrOnly);
    for index in 0..MAX_REGIONS {
        let id = if index % 3 == 1 { "tv_power" } else { "side" };
        assert!(
            map.add(Action::Infrared, id, "Key", "", false, index % 3 == 0)
                .is_some()
        );
    }
    for index in 0..MAX_REGIONS {
        let key = map.at(index).unwrap();
        assert_eq!(
            key.deliver(map.family, map.mode, Available::default(), false),
            [Infrared, RequiresApi, Missing][index % 3]
        );
    }
}

#[test]
fn disc_tray_requires_a_deliberate_ir_assignment() {
    let key = |action, value| Binding::new(Device::Disc, action, "eject", value, false, true);
    for mode in [IpFirst, IrOnly] {
        let send =
            |binding: Binding| binding.deliver(Device::Disc, mode, Available::default(), false);
        assert_eq!(send(key(Action::Unavailable, "Not assigned")), Disabled);
        assert_eq!(send(key(Action::Key, "home")), RequiresApi);
        assert_eq!(send(key(Action::Infrared, "")), Infrared);
    }
    assert_eq!(
        key(Action::Infrared, "").deliver(Device::Disc, IpOnly, Available::default(), false),
        NoApi
    );
    assert!(permits_ir(Device::Disc, Action::Key, "home", "home"));
    assert!(!permits_ir(Device::Disc, Action::Infrared, "power", ""));
    assert!(permits_ir(Device::Tv, Action::Key, "eject", "home"));
}

#[test]
fn receiver_sleep_and_zone_two_never_fall_back_to_a_learned_command() {
    for id in ["sleep", "zone2"] {
        for mode in [IpFirst, IrOnly] {
            let explicit = Binding::new(Device::Receiver, Action::Infrared, id, "", false, true);
            let backup = Binding::new(Device::Receiver, Action::Key, id, "info", true, true);
            for menu in [false, true] {
                let offer = Available {
                    menu,
                    ..Default::default()
                };
                assert_eq!(
                    explicit.deliver(Device::Receiver, mode, offer, false),
                    RequiresApi
                );
                let expected = if menu && mode == IpFirst {
                    Api
                } else {
                    RequiresApi
                };
                assert_eq!(
                    backup.deliver(Device::Receiver, mode, offer, false),
                    expected
                );
            }
            // A private TV layout need not share the receiver's reserved IDs.
            let tv = Binding::new(Device::Tv, Action::Infrared, id, "", false, true);
            assert_eq!(
                tv.deliver(Device::Tv, mode, Available::default(), false),
                Infrared
            );
        }
    }
}

#[test]
fn preview_and_dispatch_agree_even_if_an_old_ir_command_is_assigned() {
    let all = Available {
        own: true,
        port: true,
        input: true,
        receiver: true,
        compression: true,
        ..Default::default()
    };
    for id in [
        "power", "tv_power", "quick_1", "quick_2", "quick_3", "quick_4",
    ] {
        assert!(!permits_ir(Device::Tv, Action::Infrared, id, ""));
        let key = Binding::new(Device::Tv, Action::Infrared, id, "", false, true);
        for mode in [IpFirst, IrOnly] {
            assert_eq!(key.deliver(Device::Tv, mode, all, false), RequiresApi);
        }
    }
    for (action, values) in [
        (Action::TvInput, &["HDMI_2"][..]),
        (Action::ReceiverInput, &["BD"]),
        (
            Action::Key,
            &[
                "wheel_up",
                "wheel_down",
                "tv_cc",
                "volume_up",
                "volume_down",
                "mute",
            ],
        ),
        (
            Action::ReceiverVolume,
            &["volume_up", "volume_down", "mute"],
        ),
        (
            Action::ReceiverCompression,
            &["off", "low", "medium", "high", "auto"],
        ),
    ] {
        for &value in values {
            assert!(!permits_ir(Device::Tv, action, "up", value));
            let mut map = Map::new(Device::Tv, IpFirst);
            map.add(action, "up", "Up", value, false, true).unwrap();
            let key = map.at(0).unwrap();
            assert_eq!(key.deliver(Device::Tv, IpFirst, all, false), Api);
            assert_eq!(
                key.deliver(Device::Tv, IpFirst, Available::default(), false),
                RequiresApi
            );
            assert_eq!(key.deliver(Device::Tv, IrOnly, all, false), RequiresApi);
        }
    }
    assert!(permits_ir(Device::Tv, Action::Key, "ok", "select"));
    assert!(!permits_ir(
        Device::Tv,
        Action::Unavailable,
        "ok",
        "Unassigned"
    ));
    for (assigned, via) in [(false, Missing), (true, Infrared)] {
        let ok = Binding::new(Device::Tv, Action::Key, "ok", "select", false, assigned);
        assert_eq!(ok.deliver(Device::Tv, IpFirst, all, false), Api);
        assert_eq!(
            ok.deliver(Device::Tv, IpFirst, Available::default(), false),
            via
        );
        assert_eq!(ok.deliver(Device::Tv, IrOnly, all, false), via);
        assert_eq!(
            ok.deliver(Device::Tv, IpOnly, Available::default(), false),
            NoApi
        );
    }
}

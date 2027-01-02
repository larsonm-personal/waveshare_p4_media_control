//! Run the real live dial with a fake clock. Only touch can opt into the
//! phone. Neither a restored sample nor a new subscription inherits a press.
use puck_controller::live::{Bluetooth, Dial, Effects, Facts, Publication, Readings};
use puck_dial::model::{Key, Scene, View};
use puck_panel::Edge;
use puck_policy::dial::browser::{Action, Gesture};
use std::num::NonZeroU16;

fn tick(d: &mut Dial, now: u64, input: Option<Action>) -> (Publication, Effects) {
    d.update(
        &Facts {
            now,
            input,
            ..Default::default()
        },
        false,
        None,
        None,
    )
    .unwrap()
}

fn tap(d: &mut Dial, now: u64, x: i32, y: i32) -> Effects {
    d.contact(Edge::Down, x, y);
    d.contact(Edge::Up, x, y);
    tick(d, now, None).1
}

fn phone() -> Dial {
    let mut d = Dial::new(None, None);
    d.players.bluetooth = Bluetooth {
        player: Scene::Phone,
        media: NonZeroU16::new(2),
        navigation: None,
    };
    let facts = Facts {
        now: 10,
        readings: Some(Readings::default()),
        ..Default::default()
    };
    d.update(&facts, false, None, None).unwrap();
    d
}

#[test]
fn manual_phone_requires_local_choice_and_exits_on_loss_or_sleep() {
    let mut d = phone();
    assert_eq!(d.surface.at(233, 233), Key::UseRemote);
    tick(&mut d, 11, Some(Action::Gesture(Gesture::Tap([233; 4]))));
    assert!(!d.controlling_phone());
    assert!(tap(&mut d, 12, 233, 233).bluetooth.is_none());
    assert!(d.controlling_phone());
    assert_eq!(d.face.view, View::Remote);
    assert!(!d.face.playback_known && !d.face.playing && d.face.progress.is_none());
    let (frame, effect) = tick(&mut d, 13, Some(Action::Playback(Key::Next)));
    assert_eq!(frame.page, "remote");
    assert!(frame.playing.is_none());
    assert_eq!(effect.bluetooth, Some(Scene::Phone));
    assert_eq!(effect.origin.key, Key::Next);
    assert_eq!(tap(&mut d, 14, 233, 233).origin.key, Key::Play);
    assert!(tap(&mut d, 15, 233, 411).bluetooth.is_none());
    assert!(!d.controlling_phone());
    tap(&mut d, 16, 233, 233);
    assert!(d.controlling_phone());
    d.players.bluetooth.media = NonZeroU16::new(3);
    let (_, effect) = tick(&mut d, 17, Some(Action::Playback(Key::Play)));
    assert!(effect.bluetooth.is_none() && effect.action.is_none());
    assert!(!d.controlling_phone());
    tap(&mut d, 18, 233, 233);
    assert!(d.controlling_phone());
    assert!(tick(&mut d, 100_000, None).0.dark);
    assert!(!d.controlling_phone());
    assert!(tap(&mut d, 86_400_000, 233, 233).bluetooth.is_none());
    assert!(!d.controlling_phone());
}

#[test]
fn unready_or_wrong_player_never_offers_direct_control() {
    let mut d = phone();
    for output in [
        Bluetooth::default(),
        Bluetooth {
            player: Scene::Phone,
            ..Default::default()
        },
        Bluetooth {
            player: Scene::Shield,
            media: NonZeroU16::new(3),
            navigation: None,
        },
    ] {
        d.players.bluetooth = output;
        tick(&mut d, 12, None);
        assert_ne!(d.surface.at(233, 233), Key::UseRemote);
        d.press(Key::UseRemote);
        assert!(!d.controlling_phone());
    }
}

#[cfg(feature = "recording")]
#[test]
fn recovery_cannot_redirect_an_old_toggle_even_to_the_same_phone() {
    use puck_controller::recording::Recorded;
    for input in ["BT", "MPLAY", "BD"] {
        let mut d = phone();
        tap(&mut d, 20, 233, 233);
        let sample = json_values::json!({"denon":{"on":true,"input":input,"db":-40,"muted":false},
            "shield":{"on":true,"buttons":true,"app_id":"player"}});
        let record = Recorded::new(&sample);
        let facts = Facts {
            now: 30,
            readings: Some(record.readings()),
            input: Some(Action::Playback(Key::Play)),
            ..Default::default()
        };
        let (frame, actions) = d.update(&facts, false, None, None).unwrap();
        assert_eq!(frame.page, "home");
        assert!(!d.controlling_phone());
        assert_ne!(d.surface.at(233, 233), Key::UseRemote);
        assert!(actions.bluetooth.is_none() && actions.action.is_none());
    }
}

#[test]
fn a_new_scene_ends_the_override_before_any_further_press() {
    let mut d = phone();
    tap(&mut d, 11, 233, 233);
    assert!(d.controlling_phone());
    d.press(Key::Scene1);
    let (_, effect) = tick(&mut d, 12, None);
    assert!(!d.controlling_phone());
    assert!(effect.bluetooth.is_none());
    let (_, effect) = tick(&mut d, 13, Some(Action::Playback(Key::Play)));
    assert!(effect.bluetooth.is_none());
}

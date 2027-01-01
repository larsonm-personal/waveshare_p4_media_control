//! LVGL queues edges. Only the room owner may resolve and consume a release.
use json_values::{JsonExt, json};
use puck_config::{files::factory, handsets};
use puck_controller::live::{DeviceKeys, Dial, Handset, Remotes};
use puck_dial::model::{Face, Key};
use puck_panel::Edge;
use puck_panel::Point;
use puck_policy::{
    bindings::{Device, catalog::Verb},
    routing::{Delivery, Pins},
};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
};

const CENTER: Point = Point { x: 233, y: 233 };

fn handset() -> Handset {
    handset_for("tv")
}
fn handset_for(device: &str) -> Handset {
    let profile = handsets::parse(&json!({
        "version": 1,
        "id": "sample",
        "revision": 1,
        "device": device,
        "name": "Test",
        "image": {
            "file": "face.svg", "width": 100, "height": 180,
            "source": "Test", "sha256": "0".repeat(64)
        },
        "buttons": [{
            "id": "ok",
            "label": "OK",
            "polygon": [[35, 80], [65, 80], [65, 110], [35, 110]],
            "action": { "action": "remote.key", "key": "select" }
        }]
    }))
    .unwrap();
    Handset {
        profile,
        svg: Arc::new(|| Some("<svg/>".into())),
        current: None,
    }
}
fn face() -> Face {
    let mut f = Face {
        pages: factory().model.pages.bindings.clone(),
        ..Default::default()
    };
    f.settings.remote_min_button_px = 48;
    f
}
fn select(panel: &mut Remotes) {
    panel.configure(&json!({"tv":{"profile":"sample","revision":1}}));
}
fn open(panel: &mut Remotes, face: &mut Face) {
    panel.request(Key::TvHandset);
    panel.update_view(face, None);
}
fn setup() -> (Remotes, Face) {
    let mut panel = Remotes::new(Some(Box::new(|_| Some(handset()))));
    let mut face = face();
    select(&mut panel);
    open(&mut panel, &mut face);
    assert_eq!(panel.role(), "tv");
    (panel, face)
}
fn tap(panel: &mut Remotes) {
    panel.pointer(Edge::Down, CENTER);
    panel.pointer(Edge::Up, CENTER);
}
fn delivered(panel: &mut Remotes) -> bool {
    panel.process();
    let api = DeviceKeys {
        tv: vec!["select"],
        ..Default::default()
    };
    let result = panel.take("tv", Some(&api), false);
    assert!(panel.take("tv", Some(&api), false).is_none());
    if let Some(press) = result {
        assert_eq!(
            (press.device, press.index, press.verb, press.via),
            (Device::Tv, 0, Verb::Key, Delivery::Api)
        );
        true
    } else {
        false
    }
}

#[test]
fn replacing_a_device_cancels_held_and_queued_touches() {
    let mut dial = Dial::new(None, None);
    let original = Pins {
        receiver: 1,
        ..Default::default()
    };
    let replacement = Pins {
        receiver: 2,
        ..original
    };
    let mut display = Face::default();
    display.controls.playback = true;
    dial.surface.controls(&display).unwrap();
    dial.touch_sources(original);

    dial.surface.pointer(Edge::Down, CENTER);
    dial.touch_sources(original);
    assert_eq!(dial.surface.pointer(Edge::Up, CENTER).key, Key::Play);

    dial.surface.pointer(Edge::Down, CENTER);
    dial.touch_sources(replacement);
    assert_eq!(dial.surface.pointer(Edge::Up, CENTER).key, Key::None);

    dial.contact(Edge::Down, CENTER.x, CENTER.y);
    dial.touch_sources(original);
    dial.contact(Edge::Up, CENTER.x, CENTER.y);
    while let Some(sample) = dial.surface.take() {
        assert_eq!(dial.surface.handle(sample).key, Key::None);
    }
    dial.surface.pointer(Edge::Down, CENTER);
    assert_eq!(dial.surface.pointer(Edge::Up, CENTER).key, Key::Play);
}

#[test]
fn a_new_scenes_tap_works_after_a_rejoin_discards_a_queued_contact() {
    let mut dial = Dial::new(None, None);
    let mut face = Face::default();
    face.controls.navigation = true;
    dial.surface.controls(&face).unwrap();
    let scenes = Point { x: 233, y: 411 };
    assert_eq!(dial.surface.at(scenes.x, scenes.y), Key::Scenes);

    // A reconnect can replace the targets after the display task has
    // queued a contact and before the room consumes it.
    dial.contact(Edge::Down, scenes.x, scenes.y);
    dial.contact(Edge::Up, scenes.x, scenes.y);
    dial.touch_sources(Pins {
        receiver: 1,
        ..Default::default()
    });
    let interrupted = dial.surface.take().unwrap();
    assert!(matches!(interrupted.edge, Edge::Lost));
    assert_eq!(dial.surface.handle(interrupted).key, Key::None);
    let release = dial.surface.take().unwrap();
    assert_eq!(dial.surface.handle(release).key, Key::None);

    dial.contact(Edge::Down, scenes.x, scenes.y);
    dial.contact(Edge::Up, scenes.x, scenes.y);
    let down = dial.surface.take().unwrap();
    assert_eq!(dial.surface.handle(down).key, Key::None);
    let up = dial.surface.take().unwrap();
    assert_eq!(dial.surface.handle(up).key, Key::Scenes);
    assert!(!dial.surface.waiting());
}

#[test]
fn a_held_handset_key_cannot_cross_a_tv_replacement() {
    let mut dial = Dial::new(None, None);
    let (panel, face) = setup();
    dial.panel = panel;
    *dial.face = face;
    let original = Pins {
        tv: 7,
        ..Default::default()
    };
    dial.touch_sources(original);

    dial.panel.pointer(Edge::Down, CENTER);
    dial.panel.process();
    dial.touch_sources(original);
    dial.panel.pointer(Edge::Up, CENTER);
    assert!(delivered(&mut dial.panel));

    dial.panel.pointer(Edge::Down, CENTER);
    dial.panel.process();
    dial.touch_sources(Pins { tv: 8, ..original });
    dial.panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut dial.panel));
    tap(&mut dial.panel);
    assert!(delivered(&mut dial.panel));
}

#[test]
fn releases_are_consumed_once_even_when_denied() {
    let (mut panel, _) = setup();
    let api = DeviceKeys {
        tv: vec!["select"],
        ..Default::default()
    };
    tap(&mut panel);
    assert!(panel.take("tv", Some(&api), false).is_none());
    assert!(delivered(&mut panel));
    tap(&mut panel);
    panel.process();
    let denied = panel
        .take("tv", Some(&DeviceKeys::default()), false)
        .unwrap();
    assert!(!matches!(denied.via, Delivery::Api | Delivery::Infrared));
    assert!(!delivered(&mut panel));
    for (observed, available) in [("disc", Some(&api)), ("tv", None)] {
        tap(&mut panel);
        panel.process();
        assert!(panel.take(observed, available, false).is_none());
        assert!(!delivered(&mut panel));
        panel.feedback("");
    }
}

#[test]
fn holds_repaint_only_the_outline_and_loss_cancels() {
    let (mut panel, mut face) = setup();
    panel.damage(&face, &mut Vec::new());
    panel.pointer(Edge::Down, CENTER);
    assert!(!delivered(&mut panel));
    assert!(panel.held());
    panel.update_view(&mut face, None);
    let outline = &face.overlay.as_ref().unwrap().outline;
    assert_eq!(outline.len(), 4);
    let mut dirty = Vec::new();
    panel.damage(&face, &mut dirty);
    assert_eq!(dirty.len(), 1);
    let rect = dirty[0];
    for p in outline {
        assert!((rect.x1..=rect.x2).contains(&p.x));
        assert!((rect.y1..=rect.y2).contains(&p.y));
    }
    assert!(rect.x2 - rect.x1 < 465);
    panel.pointer(Edge::Up, CENTER);
    assert!(delivered(&mut panel));
    panel.pointer(Edge::Down, CENTER);
    assert!(!delivered(&mut panel));
    panel.pointer(Edge::Lost, CENTER);
    panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut panel));
}

#[test]
fn a_fresh_handset_press_after_overflow_delivers_only_the_new_button() {
    let (mut panel, _) = setup();
    panel.pointer(Edge::Down, CENTER);
    for i in 1..16 {
        panel.pointer(Edge::Move, Point { x: 233 + i, y: 233 });
    }
    tap(&mut panel);
    assert!(delivered(&mut panel));
    assert!(!delivered(&mut panel));
}

#[test]
fn reversal_overflow_close_and_rotation_cancel_input() {
    let (mut panel, mut face) = setup();
    panel.pointer(Edge::Down, CENTER);
    panel.pointer(Edge::Move, Point { x: 233, y: 249 });
    panel.pointer(Edge::Move, CENTER);
    panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut panel));
    panel.pointer(Edge::Down, CENTER);
    for i in 0..100 {
        panel.pointer(
            Edge::Move,
            Point {
                x: 230 + i % 3,
                y: 233,
            },
        );
    }
    panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut panel));
    tap(&mut panel);
    assert!(delivered(&mut panel));
    tap(&mut panel);
    panel.close(&mut face);
    open(&mut panel, &mut face);
    assert!(!delivered(&mut panel));
    tap(&mut panel);
    panel.process();
    panel.turn(1);
    assert!(!delivered(&mut panel));
    panel.pointer(Edge::Down, CENTER);
    panel.process();
    panel.turn(1);
    panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut panel));
}

#[derive(Default)]
struct Store {
    loads: AtomicUsize,
    opens: AtomicUsize,
    generation: AtomicUsize,
    missing: AtomicBool,
    replace_during_read: AtomicBool,
}
impl Store {
    fn replace(&self) {
        self.generation.fetch_add(1, SeqCst);
    }
    fn load(self: &Arc<Self>) -> Handset {
        self.loads.fetch_add(1, SeqCst);
        let mut h = handset();
        let pin = self.generation.load(SeqCst);
        let owner = self.clone();
        h.current = Some(Arc::new(move || owner.generation.load(SeqCst) == pin));
        let store = self.clone();
        h.svg = Arc::new(move || {
            store.opens.fetch_add(1, SeqCst);
            if store.replace_during_read.load(SeqCst) {
                store.replace();
            }
            if store.missing.load(SeqCst) {
                return None;
            }
            Some("<svg/>".into())
        });
        h
    }
}

#[test]
fn retain_the_map_but_drop_cold_and_revoked_pictures() {
    let store = Arc::new(Store::default());
    let reader = store.clone();
    let mut panel = Remotes::new(Some(Box::new(move |_| Some(reader.load()))));
    let mut face = face();
    select(&mut panel);
    assert!(panel.installed("tv").is_some());
    assert!(panel.installed("other").is_none());
    assert_eq!(store.opens.load(SeqCst), 0);
    open(&mut panel, &mut face);
    let image = Rc::downgrade(&panel.art().unwrap());
    let serial = panel.art().unwrap().serial;
    panel.close(&mut face);
    assert!(image.upgrade().is_none());
    open(&mut panel, &mut face);
    let reopened = Rc::downgrade(&panel.art().unwrap());
    assert_ne!(panel.art().unwrap().serial, serial);
    assert_eq!(store.opens.load(SeqCst), 2);
    assert_eq!(store.loads.load(SeqCst), 1);
    tap(&mut panel);
    panel.process();
    store.replace();
    assert!(!delivered(&mut panel));
    assert!(panel.installed("tv").is_none());
    panel.update_view(&mut face, None);
    assert!(!panel.viewing());
    assert!(reopened.upgrade().is_none());
    select(&mut panel);
    store.missing.store(true, SeqCst);
    open(&mut panel, &mut face);
    assert!(!panel.viewing());
    assert!(panel.installed("tv").is_some());
    store.missing.store(false, SeqCst);
    store.replace_during_read.store(true, SeqCst);
    open(&mut panel, &mut face);
    assert!(!panel.viewing());
    assert!(panel.installed("tv").is_none());
}

#[test]
fn stale_duplicate_and_unknown_bindings_cannot_be_installed() {
    for case in ["revision", "duplicate", "key", "valid"] {
        let mut panel = Remotes::new(Some(Box::new(move |_| {
            let mut h = handset();
            match case {
                "revision" => h.profile.revision = 2,
                "duplicate" => h.profile.buttons.push(h.profile.buttons[0].clone()),
                "key" => h.profile.buttons[0].value = "invalid".into(),
                _ => {}
            }
            Some(h)
        })));
        select(&mut panel);
        assert_eq!(panel.installed("tv").is_some(), case == "valid", "{case}");
    }
}

#[test]
fn fallback_depends_on_the_physical_key_as_well_as_the_action() {
    use Delivery::{Api, Disabled, Infrared, Missing, NoApi, RequiresApi};
    use puck_policy::bindings::Action;
    // Each row is a pair (API absent, API present) in each of the three modes.
    const PROTECTED: [Delivery; 6] = [NoApi, Api, RequiresApi, Api, RequiresApi, RequiresApi];
    const BLOCKED: [Delivery; 6] = [
        NoApi,
        NoApi,
        RequiresApi,
        RequiresApi,
        RequiresApi,
        RequiresApi,
    ];
    let mut checks = 0;
    for (index, mode) in ["ip_only", "ip_first", "ir_only"].into_iter().enumerate() {
        for learned in [false, true] {
            let fallback = if learned { Infrared } else { Missing };
            let ordinary = [NoApi, Api, fallback, Api, fallback, fallback];
            let explicit = [NoApi, NoApi, fallback, fallback, fallback, fallback];
            for id in [
                "power",
                "up",
                "tv_cc",
                "wheel_down",
                "quick_1",
                "play",
                "custom",
                "mute",
            ] {
                let guarded = matches!(id, "power" | "quick_1" | "mute");
                let key = match id {
                    "power" | "quick_1" | "custom" => "up",
                    _ => id,
                };
                let mut config = json!({"tv":{"profile":"sample","revision":1,"mode":mode,"ir":{"commands":{}}}});
                if learned {
                    config["tv"]["ir"]["commands"].set(id, "Learned");
                }
                for (action, value) in [
                    (Action::Unavailable, "Disabled by owner"),
                    (Action::Key, key),
                    (Action::TvInput, "HDMI_1"),
                    (Action::ReceiverInput, "GAME"),
                    (Action::ReceiverVolume, "volume_up"),
                    (Action::ReceiverCompression, "medium"),
                    (Action::Infrared, ""),
                ] {
                    let mut p = Remotes::new(Some(Box::new(move |_| {
                        let mut h = handset();
                        let button = &mut h.profile.buttons[0];
                        button.id = id.into();
                        button.label = id.into();
                        button.action = action;
                        button.value = value.into();
                        Some(h)
                    })));
                    p.configure(&config);
                    let expected = match action {
                        Action::Unavailable => [Disabled; 6],
                        Action::Infrared if guarded => BLOCKED,
                        Action::Infrared => explicit,
                        Action::Key if !guarded && !matches!(id, "tv_cc" | "wheel_down") => {
                            ordinary
                        }
                        _ => PROTECTED,
                    };
                    assert_eq!(p.resolve("tv", 0, None, false).unwrap().1, Delivery::Busy);
                    for api in [false, true] {
                        let facts = if api {
                            DeviceKeys {
                                tv: vec![value],
                                receiver: vec!["compression", "input", value],
                                tv_inputs: vec![value.to_owned()],
                                ..Default::default()
                            }
                        } else {
                            DeviceKeys::default()
                        };
                        let (_, via) = p.resolve("tv", 0, Some(&facts), false).unwrap();
                        assert_eq!(
                            via,
                            expected[2 * index + usize::from(api)],
                            "{mode} {id} {action:?} learned={learned} api={api}"
                        );
                        checks += 1;
                    }
                }
            }
        }
    }
    assert_eq!(checks, 672);
}

#[test]
fn prepared_ir_is_shared_across_presses_and_never_exposes_learned_values() {
    use puck_controller::live::{Emitter, Order, PlayerCommand};
    let link = json!({
        "destination": "remote.bedroom",
        "device": "local-codebook",
        "commands": {"up":"IR-A", "down":"IR-B", "hot":"secret", "left":null, "home":""}
    });
    let pad = Emitter::new(&link);
    assert_eq!(pad.player_keys().collect::<Vec<_>>(), ["down", "up"]);
    assert!(pad.emit("left").is_none());
    assert!(pad.emit("home").is_none());
    let a = pad.emit("up").unwrap();
    let b = pad.emit("down").unwrap();
    assert!(Arc::ptr_eq(&a, &pad.emit("up").unwrap()));
    assert!(Arc::ptr_eq(&a.destination, &b.destination));
    assert!(Arc::ptr_eq(&a.group, &b.group));
    drop(pad);
    drop(link);
    assert_eq!(&*a.command, "IR-A");
    assert_eq!(&*b.command, "IR-B");
    let cmd = PlayerCommand {
        key: "up",
        check_tv: true,
    };
    assert_eq!(
        Order::DiscPlayer(cmd, a).describe(),
        json!({"device":"disc","key":"up","routed":true,"check_tv_input":true})
    );
    assert_eq!(
        Order::Infrared(b).describe(),
        json!({"device":"home_assistant","key":"infrared"})
    );
}

#[test]
fn feedback_repaints_only_the_banner_and_only_if_the_message_changes() {
    use puck_dial::model::{DIAMETER, Rect};
    use puck_panel::Area;
    let (mut panel, mut face) = setup();
    let mut dirty = Vec::new();
    panel.damage(&face, &mut dirty);
    assert_eq!(dirty, [Area::FULL]);
    let Rect(x, y, w, h) = face.pages.layout.handset.feedback;
    let banner = Area::rect(DIAMETER / 2 + x - w / 2, DIAMETER / 2 + y - h / 2, w, h);
    for (message, changes) in [
        ("", false),
        ("Sent", true),
        ("Sent", false),
        ("Failed", true),
        ("", true),
        ("", false),
    ] {
        panel.feedback(message);
        panel.update_view(&mut face, None);
        dirty.clear();
        panel.damage(&face, &mut dirty);
        if changes {
            assert_eq!(dirty, [banner]);
        } else {
            assert!(dirty.is_empty());
        }
    }
}

#[cfg(feature = "graphics")]
#[test]
fn failed_artwork_keeps_the_handset_closed() {
    let mut panel = Remotes::new(Some(Box::new(|_| Some(handset()))));
    panel.prepare_with(|_| None);
    let mut face = face();
    select(&mut panel);
    open(&mut panel, &mut face);
    assert!(!panel.viewing());
    assert!(panel.art().is_none());
    tap(&mut panel);
    assert!(!delivered(&mut panel));
}

#[test]
fn soak_touch_loss_and_replacement() {
    let mut dial = Dial::new(None, None);
    let (panel, face) = setup();
    dial.panel = panel;
    *dial.face = face;
    let mut sources = Pins {
        tv: 1,
        ..Default::default()
    };
    dial.touch_sources(sources);
    let mut delivered_count = 0;
    let mut seed = 0x504c4159_u32;
    for step in 0..4096 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let event = (seed >> 16) % 6;
        dial.panel.pointer(Edge::Down, CENTER);
        if seed & 1 == 0 {
            dial.panel.process();
        }
        match event {
            0 => dial.panel.pointer(Edge::Lost, CENTER),
            1 => {
                sources.tv += 1;
                dial.touch_sources(sources);
            }
            2 => {
                // Adjacent identical moves coalesce. Jitter below the drag
                // threshold to exercise actual queue overflow.
                for i in 0..30 {
                    dial.panel.pointer(
                        Edge::Move,
                        Point {
                            x: 233 + i % 2,
                            y: 233,
                        },
                    );
                }
            }
            3 => {
                dial.panel.pointer(Edge::Move, Point { x: 233, y: 264 });
                dial.panel.pointer(Edge::Move, CENTER);
            }
            _ => dial.touch_sources(sources),
        }
        dial.panel.pointer(Edge::Up, CENTER);
        let sent = delivered(&mut dial.panel);
        assert_eq!(sent, event >= 4, "step={step},event={event}");
        delivered_count += u32::from(sent);
        assert!(
            !delivered(&mut dial.panel),
            "duplicate release at step {step}"
        );
    }
    assert!(delivered_count > 1200);
    tap(&mut dial.panel);
    assert!(delivered(&mut dial.panel));
}

#[test]
fn inactive_ring_explains_a_tap_but_never_selects_a_command() {
    use puck_controller::live::{Facts, Stage};
    use puck_policy::dial::browser::{Action, Gesture};
    let mut dial = Dial::new(None, None);
    let run = |d: &mut Dial, now, input| {
        let (frame, effects) = d
            .update(
                &Facts {
                    now,
                    input,
                    ..Default::default()
                },
                false,
                None,
                None,
            )
            .unwrap();
        assert!(effects.action.is_none() && effects.scene_action.is_none());
        frame.feedback
    };
    run(&mut dial, 1, None);
    dial.contact(Edge::Down, 233, 55);
    assert!(run(&mut dial, 2, None).is_none());
    dial.contact(Edge::Up, 233, 55);
    let blocked = run(&mut dial, 3, None).unwrap();
    assert_eq!(blocked.stage, Stage::Blocked);
    assert_eq!(blocked.text, "Set volume limit");
    assert!(dial.face.warning);
    assert!(run(&mut dial, 4000, None).is_none());
    for event in [Edge::Move, Edge::Lost] {
        dial.contact(Edge::Down, 233, 233);
        dial.contact(event, 230, 190);
        dial.contact(Edge::Up, 233, 233);
        assert!(run(&mut dial, 4100, None).is_none());
    }
    dial.contact(Edge::Down, 233, 233);
    run(&mut dial, 4200, None);
    dial.touch_sources(Pins {
        receiver: 2,
        ..Default::default()
    });
    dial.contact(Edge::Up, 233, 233);
    assert!(run(&mut dial, 4300, None).is_none());
    let tap = |y| Some(Action::Gesture(Gesture::Tap([233, 233, 233, y])));
    assert!(run(&mut dial, 4400, tap(190)).is_none());
    assert_eq!(
        run(&mut dial, 4500, tap(233)).unwrap().text,
        "Check player route"
    );
}

// Seed 0x504c4159, step 1. Remove the preceding successful tap and
// replace the TV before the queued Down has been processed.
#[test]
fn queued_release_after_replacement() {
    let mut dial = Dial::new(None, None);
    let (panel, face) = setup();
    dial.panel = panel;
    *dial.face = face;
    let pins = Pins {
        tv: 1,
        ..Default::default()
    };
    dial.touch_sources(pins);
    dial.panel.pointer(Edge::Down, CENTER);
    dial.touch_sources(Pins { tv: 2, ..pins });
    dial.panel.pointer(Edge::Up, CENTER);
    assert!(!delivered(&mut dial.panel));
}

#[test]
fn shield_release_before_or_after_route_change() {
    // Keep the Shield paired throughout. Only the receiver input generation changes.
    for change_first in [true, false] {
        let mut dial = Dial::new(None, None);
        dial.panel = Remotes::new(Some(Box::new(|_| Some(handset_for("shield")))));
        *dial.face = face();
        dial.panel
            .configure(&json!({"shield":{"profile":"sample","revision":1}}));
        dial.panel.request(Key::ShieldHandset);
        dial.panel.update_view(&mut dial.face, None);
        assert_eq!(dial.panel.role(), "shield");
        let api = DeviceKeys {
            shield: vec!["select"],
            ..Default::default()
        };
        let pins = Pins {
            receiver: 1,
            shield: 7,
            ..Default::default()
        };
        let changed = Pins {
            receiver: 2,
            ..pins
        };
        dial.touch_sources(pins);
        dial.panel.pointer(Edge::Down, CENTER);
        dial.panel.process();
        assert!(dial.panel.held());
        if change_first {
            dial.touch_sources(changed);
        }
        dial.panel.pointer(Edge::Up, CENTER);
        dial.panel.process();
        let press = dial.panel.take("shield", Some(&api), false);
        assert_eq!(
            press.is_some(),
            !change_first,
            "change_first={change_first}"
        );
        if let Some(key) = press {
            assert_eq!(
                (key.device, key.index, key.via),
                (Device::Shield, 0, Delivery::Api)
            );
        }
        dial.touch_sources(changed);
        dial.panel.process();
        assert!(dial.panel.take("shield", Some(&api), false).is_none());
        assert!(!dial.panel.held());
    }
}

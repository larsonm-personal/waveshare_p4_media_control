//! Drive the same clock and mocked equipment as the desktop app.
use super::*;
use denon_client::{Compression, DynamicVolume};
use puck_config::{
    roles::{Switch, Target},
    wheel::remove,
};
use puck_desktop::panel::{Drag, on_rim};
use puck_policy::scene::{AudioFacts, MAX_AGE, Sequence};
use puck_room::{Device, Phase, PlayerReport, Power as P, Snapshot};
use puck_sim::{Fault, Home as HomeReadings, Options, TvLink};

fn assert_routed(room: &Dial, index: usize, now: u64) {
    let w = Snapshot {
        cfg: &room.cfg,
        target: &room.cfg.targets[index],
        state: &room.run.host.seen,
        now,
    };
    let mut plan = w.plan(false).unwrap();
    // This check covers the physical route. Audio settings have their own test below.
    plan.settings = 0;
    let mut seq = Sequence::default();
    seq.start(plan, &w, now);
    assert_eq!(
        seq.poll(&w, now, Default::default(), &AudioFacts::default())
            .0
            .phase,
        Phase::Ready
    );
}
fn targets(mut example: Json) {
    let cfg = Config::parse(&example).unwrap();
    let routes = ["", "Blu-ray", "Media Player", "CBL/SAT", "Bluetooth"];
    let mut implicit = example.clone();
    remove(&mut implicit, "scene_worker");
    let default = Config::parse(&implicit).unwrap();
    assert_eq!((default.max_attempts, default.timeout), (3, 4000));
    assert_eq!(cfg.targets.len(), routes.len());
    for (i, t) in cfg.targets.iter().enumerate() {
        assert_eq!(t.playback as usize, i);
        assert_eq!(t.input, routes[i]);
        assert_eq!(t.switches.after_route.len(), if i == 0 { 0 } else { 2 });
        assert_eq!(t.receiver, if i == 0 { P::Off } else { P::On });
        assert_eq!(
            t.tv,
            if i == 0 || t.playback == Scene::Phone {
                P::Off
            } else {
                P::On
            }
        );
        let room = Dial::new(starting_at(&cfg, i), 0);
        assert_routed(&room, i, 0);
    }
    example["scenes"][3]["tv"] = json!("leave");
    example["scenes"][3]["playback"] = json!("roku");
    let mut custom = dial(&example);
    custom.press(Key::Scene4, 10);
    custom.tick(135);
    assert_eq!(custom.run.host.seen.tv.at(135), P::On);
    assert_eq!(custom.snapshot(135).rows[2].1, "Roku");
    assert_eq!(custom.face.time(), "-43:00");
    assert!(custom.face.source == "Roku" && custom.face.controls.playback);
    for bad in ["", "   ", "BD\rPWON", "X\n"] {
        example["scenes"][3]["input"] = json!(bad);
        let e = Config::parse(&example).unwrap_err();
        assert!(e.to_string().contains("scenes[3].input"), "{e}");
    }
}
pub(super) fn player(room: &Dial, now: u64) -> Scene {
    if room.run.host.controls(now).playback {
        room.run.host.routed
    } else {
        Scene::Off
    }
}
fn join_playback(mut cfg: Config) {
    cfg.initial = cfg.scene_index("disc").unwrap();
    let restore = Arc::new(cfg.clone());
    let mut room = Dial::create(
        restore.clone(),
        0,
        Options {
            restore: Some(Box::new(move || Some(restore.clone().into()))),
            ..Default::default()
        },
        None,
    );
    let start = room.snapshot(0).face;
    assert!(
        start.active == Scene::Disc
            && start.playing
            && start.percentage().is_some_and(|p| p > 0)
            && !start.time().is_empty()
    );
    assert!(!start.scene_tiles[0].selected && room.run.host.status().phase == Phase::Ready);
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Off)); // Disc requests Medium.
    room.room_event("i", 10);
    room.tick(10);
    assert!(room.snapshot(10).face.time().is_empty() && !room.snapshot(10).face.controls.playback);
    room.tick(135);
    assert!(player(&room, 135) == Scene::Shield);
    room.press(Key::Settings, 140);
    room.press(Key::RestoreDefaults, 150);
    room.press(Key::ConfirmDefaults, 160);
    assert!(
        player(&room, 160) == Scene::Shield && !room.snapshot(160).face.scene_tiles[1].selected
    );
    assert!(room.run.host.seen.input.at(160) == "Media Player");
    assert!(
        room.run
            .host
            .log
            .lines
            .iter()
            .all(|(_, s)| !s.contains("Sent ") && !s.contains("Selected "))
    );

    // The first accepted command may finish after link loss. Its old goal,
    // audio settings and any new taps while offline must not run on reconnect.
    room.press(Key::Scene3, 200);
    assert!(room.run.host.status().command.device() == Device::Input);
    room.room_event("n", 210);
    room.tick(210);
    room.press(Key::Scene1, 220);
    room.press(Key::Off, 230);
    room.room_event("n", 240);
    room.tick(240);
    assert!(!room.snapshot(240).face.controls.playback);
    room.tick(950);
    assert!(player(&room, 950) == Scene::Roku && !room.snapshot(950).face.scene_tiles[2].selected);
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Off));
    assert!(room.run.host.status().phase == Phase::Ready);
    assert_eq!(
        room.run
            .host
            .log
            .lines
            .iter()
            .filter(|(_, s)| s.contains("Sent "))
            .count(),
        1
    );
    // Shared inputs are usable only when the corresponding players agree.
    cfg.targets[2].input = "BD".into();
    for other in [Scene::Shield, Scene::Off, Scene::Disc] {
        cfg.targets[2].playback = other;
        let face = Dial::new(Arc::new(cfg.clone()), 0).face;
        assert!(!face.scene_tiles[0].selected && !face.scene_tiles[1].selected);
        assert!(face.controls.volume && face.controls.playback == (other == Scene::Disc));
        assert!(face.time().is_empty() == (other != Scene::Disc));
    }
}

fn fresh_reports(cfg: &Arc<Config>) {
    let mut room = Dial::new(cfg.clone(), 0);
    let report = |source, stamp| PlayerReport {
        source,
        stamp,
        clock: Playback {
            position: 1000,
            duration: 10000,
            sampled_at: stamp,
            playing: true,
        },
        ..Default::default()
    };
    room.run.host.player = PlayerReport::default();
    let controls = room.run.host.controls(0);
    assert!(controls.volume && !controls.playback);
    room.tick(10);
    room.run.host.player = PlayerReport {
        audio: "AAC".into(),
        video: "H.264".into(),
        title: "First".into(),
        ..report(Scene::Shield, 10)
    };
    let mut face = Face::default();
    let mut home = HomeReadings::default();
    home.show(&mut face, &room.run, &room.devices.avr, 10);
    assert!(
        face.controls.playback
            && face.audio == "AAC"
            && face.video == "H.264"
            && face.detail == "First"
    );
    let delayed = room.run.host.seen.clone();
    let old = room.run.host.player.clone();
    room.run.set_connected(false, 20);
    room.run.set_connected(true, 30);
    room.run.host.seen = delayed;
    room.run.host.discard_earlier();
    assert!(!room.run.host.controls(30).volume && room.run.host.seen.input.text(30).is_empty());
    room.tick(31);
    room.run.host.player = old;
    let controls = room.run.host.controls(31);
    assert!(controls.volume && !controls.playback);
    home.show(&mut face, &room.run, &room.devices.avr, 31);
    assert!(face.audio == "Waiting for player" && face.video.is_empty() && face.detail.is_empty());
    assert!(face.time().is_empty() && face.progress.is_none());
    room.tick(40);
    room.run.host.player = report(Scene::Disc, 40);
    assert!(!room.run.host.controls(40).playback);
    room.tick(50);
    room.run.host.player = report(Scene::Shield, 50);
    home.show(&mut face, &room.run, &room.devices.avr, 50);
    assert!(
        face.controls.playback
            && face.audio.is_empty()
            && face.video.is_empty()
            && face.detail.is_empty()
    );
    room.devices.read(&mut room.run.host.seen, 100);
    let stale = room.run.host.controls(50 + MAX_AGE);
    assert!(stale.volume && !stale.playback);
    assert!(!room.run.host.room_off(100 + MAX_AGE));

    let mut off = Dial::new(starting_at(cfg, 0), 0);
    assert!(off.face.view == View::Scenes && !off.face.can_turn_off);
    off.room_event("n", 1);
    off.devices.set_fault(Fault::Offline, off.devices.slot);
    off.press(Key::Home, 2);
    off.room_event("n", 3);
    off.tick(3);
    assert!(off.face.view != View::Scenes && off.snapshot(3).status == "Room state unknown");
    off.devices.set_fault(Fault::Normal, off.devices.slot);
    off.tick(4);
    assert!(off.face.view == View::Scenes && off.snapshot(4).status == "Room off");
}

fn pairs(mut cfg: Config, link: TvLink) {
    let end = if link == TvLink::Independent {
        6001
    } else {
        10001
    };
    let keys = [Key::Off, Key::Scene1, Key::Scene2, Key::Scene3, Key::Scene4];
    for i in 0..cfg.targets.len() {
        cfg.initial = i;
        for (j, key) in keys.into_iter().enumerate() {
            let mut room = Dial::create(
                Arc::new(cfg.clone()),
                0,
                Options {
                    link,
                    ..Default::default()
                },
                None,
            );
            room.press(key, 1);
            for t in (126..=end).step_by(125) {
                room.tick(t);
            }
            let linked_change =
                link != TvLink::Independent && cfg.targets[i].tv != cfg.targets[j].tv;
            if i != 0 && j != 0 && !linked_change {
                let s = &room.run.host.seen;
                assert_eq!(
                    (
                        s.switches[0].since(),
                        s.switches[1].since(),
                        s.receiver.since()
                    ),
                    (0, 0, 0)
                );
            }
            assert_eq!(
                room.run.host.status().phase,
                Phase::Ready,
                "{i}->{j}, link {link:?}"
            );
            assert_routed(&room, j, end);
            assert_eq!(
                room.snapshot(end).status,
                if j == 0 { "Room off" } else { "Playing" }
            );
        }
    }
}

fn transitions(mut cfg: Config) {
    cfg.initial = 0;
    cfg.timeout = 1000; // Shorter than Plug B's two-second response.
    let mut room = Dial::new(Arc::new(cfg), 0);
    let stops = |r: &Dial| {
        r.run
            .host
            .log
            .lines
            .iter()
            .filter(|(_, s)| s.contains("Sent Plug B off"))
            .count()
    };
    assert!(room.face.view == View::Scenes);
    room.press(Key::Scene1, 100);
    assert!(room.run.host.seen.receiver.at(100) == P::Off);
    assert!(!room.snapshot(100).face.controls.volume && room.snapshot(100).face.volume == "--");
    room.turn(1, 101);
    room.press(Key::Mute, 102);
    room.tick(225);
    assert!(
        room.run.host.seen.receiver.at(225) == P::On && room.run.host.seen.tv.at(225) == P::Off
    );
    assert!(room.snapshot(225).face.volume == "-32.0" && !room.snapshot(225).face.muted);
    room.tick(350);
    room.tick(475);
    assert!(room.run.host.seen.input.at(475) == "Blu-ray");
    assert!(room.snapshot(475).face.controls.playback);
    room.tick(3224);
    assert!(room.snapshot(3224).status == "Plug A on in 1 s");
    room.tick(3225);
    assert!(room.run.host.seen.switches[0].at(3225) == P::Off);
    room.tick(3350);
    assert!(
        room.run.host.seen.switches[0].at(3350) == P::On
            && room.run.host.seen.switches[1].at(3350) == P::Off
    );
    room.tick(3475);
    assert!(room.run.host.seen.switches[1].at(3475) == P::On);
    room.press(Key::Scene4, 3500);
    assert!(room.run.host.status().phase == Phase::Finishing); // Disc audio was already sent.
    room.tick(3625);
    room.tick(3750);
    room.tick(3875);
    assert!(
        room.run.host.seen.tv.at(3875) == P::Off
            && room.run.host.seen.input.at(3875) == "Bluetooth"
    );
    assert!(
        room.run.host.seen.switches[0].since() == 3350
            && room.run.host.seen.switches[1].since() == 3475
    );

    room.apply_test(Fault::Slow, 3900); // Slow B
    room.press(Key::Off, 4000);
    room.tick(4125);
    assert!(
        room.run.host.seen.switches[0].at(4125) == P::Off
            && room.run.host.seen.switches[1].at(4125) == P::On
    );
    room.tick(5125); // The original response is still on the way.
    assert!(
        room.run.host.status().phase == Phase::Confirming && room.run.host.status().attempt == 2
    );
    assert!(stops(&room) == 1);
    room.tick(6125);
    assert!(stops(&room) == 1);
    assert!(room.snapshot(6125).status == "Denon off in 3 s");
    assert!(
        room.snapshot(6125).face.notice == "Denon off"
            && room.snapshot(6125).face.detail == "in 3 s"
    );
    room.press(Key::Scene2, 9025);
    for t in (9150..=11775).step_by(125) {
        room.tick(t);
    }
    assert!(
        room.run.host.seen.receiver.at(11775) == P::On
            && room.run.host.seen.receiver.since() == 225
    );
    assert!(room.run.host.seen.input.at(11775) == "Media Player");
    assert!(
        room.run.host.seen.switches[0].at(11775) == P::On
            && room.run.host.seen.switches[1].at(11775) == P::On
    );
    room.press(Key::Off, 12000);
    room.tick(12125);
    room.press(Key::Scene2, 12250); // B already accepted the off request.
    assert!(room.run.host.status().phase == Phase::Finishing);
    room.tick(14125);
    assert!(room.run.host.seen.switches[1].at(14125) == P::Off);
    room.tick(14250);
    room.tick(16250);
    assert!(room.run.host.seen.switches[1].at(16250) == P::On);
    assert!(room.run.host.seen.receiver.since() == 225);
    room.press(Key::Off, 17000);
    room.tick(17125);
    room.tick(19125);
    room.tick(22125);
    assert!(room.run.host.seen.receiver.at(22125) == P::On);
    room.tick(22250);
    assert!(
        room.run.host.seen.receiver.at(22250) == P::Off && room.run.host.seen.tv.at(22250) == P::On
    );
    room.tick(22375);
    assert!(room.run.host.seen.tv.at(22375) == P::Off && room.face.view == View::Scenes);
    assert!(
        room.snapshot(22375).status == "Room off" && room.snapshot(22375).face.notice.is_empty()
    );
    room.tick(14422375);
    assert!(room.power.screen == Screen::Asleep);
}

fn faults(cfg: &Arc<Config>) -> Dashboard {
    let mut cancelled = Dial::new(cfg.clone(), 0);
    cancelled.press(Key::Off, 20);
    let mut pending = cancelled.snapshot(20).face;
    let cancel = probe(&pending).at(233, 233);
    assert!(cancel == Key::CancelScene);
    Arc::make_mut(&mut pending.pages).scenes.cancel = Key::None;
    assert!(probe(&pending).at(233, 233) == Key::None);
    cancelled.press(cancel, 30);
    cancelled.tick(10000);
    assert!(cancelled.run.host.seen.receiver.at(10000) == P::On);

    let mut room = Dial::new(cfg.clone(), 0);
    room.apply_test(Fault::Offline, 2);
    room.press(Key::Off, 100);
    room.tick(225);
    assert!(room.snapshot(225).rows[3].1 == "Off  /  Unknown");
    room.tick(4225);
    assert!(
        !room.snapshot(4225).retry
            && room.snapshot(4225).note == "Audio off  /  2/3  /  No reading"
    );
    room.tick(8225);
    room.tick(12225);
    let held = room.snapshot(12225);
    assert!(held.retry && held.status == "Plug B timed out");
    assert!(
        held.face.view == View::Scenes
            && held.face.warning
            && held.face.notice == "Plug B"
            && held.face.detail == "Timed out"
    );
    let held_taps = probe(&held.face);
    assert!(held_taps.at(233, 233) == Key::RetryOff && held_taps.at(330, 130) == Key::Scene2);
    let mut no_center = held.face.clone();
    Arc::make_mut(&mut no_center.pages).scenes.center = Key::None;
    assert!(probe(&no_center).at(233, 233) == Key::None);
    assert!(
        room.run.host.seen.receiver.at(12225) == P::On && room.run.host.seen.tv.at(12225) == P::On
    );

    room.apply_test(Fault::Stuck, 12300); // Stuck on. Recovery alone does not restart a failed scene.
    assert!(room.snapshot(12300).retry);
    room.press(held_taps.at(233, 233), 12400);
    assert!(probe(&room.snapshot(12400).face).at(233, 233) == Key::CancelScene);
    room.tick(12525);
    room.apply_test(Fault::Normal, 12600); // Normal again. The retry should finish shutdown unaided.
    room.tick(16400);
    room.tick(16525);
    assert!(room.snapshot(16525).status == "Denon off in 3 s");
    room.tick(19525);
    room.tick(19650);
    room.tick(19775);
    assert!(room.snapshot(19775).status == "Room off");
    held
}

fn diagnostics(mut doc: Json) {
    // The lamp sorts first. The retry control still exercises the protected outlet.
    doc["switches"]["lamp"] = json!({"label":"Lamp","via":"home_assistant"});
    let mut expanded = dial(&doc);
    expanded.apply_test(Fault::Offline, 2);
    assert!(expanded.snapshot(2).plug_test == "Plug B lost");
    assert!(expanded.run.host.seen.switches[2].at(2) == P::Unknown);
    assert!(expanded.run.host.seen.switches[1].at(2) == P::On);
    expanded.open_picker();
    expanded.move_picker(true); // Wrap from the last protected switch to the lamp.
    assert!(expanded.snapshot(2).rows[1].1 == "Lamp");
    assert!(expanded.snapshot(2).plug_test == "Plug B lost"); // Browsing changes nothing.
    expanded.selection = None;
    expanded.open_picker();
    assert!(expanded.snapshot(2).rows[1].1 == "Plug B");
    expanded.move_picker(false);
    expanded.apply_test(Fault::Stuck, 3);
    assert!(
        expanded.snapshot(3).plug_test == "Plug A stuck"
            && expanded.snapshot(3).switch_picker.is_none()
    );
    assert!(expanded.run.host.seen.switches[2].at(3) == P::On);
    expanded.press(Key::Off, 4);
    expanded.open_picker();
    expanded.move_picker(false);
    expanded.apply_test(Fault::Offline, 5);
    expanded.tick(129);
    assert!(expanded.run.host.seen.outlet(1).at(129) == P::On); // Already ignored by Plug A.
    assert!(expanded.run.host.seen.outlet(0).at(129) == P::Unknown);

    let mut idle = dial(&doc);
    idle.open_picker();
    assert!(idle.snapshot(MAX_AGE).rows[2].1 == "Stale"); // Picker still owns the reading row.

    remove(&mut doc["switches"], "sub_b");
    remove(&mut doc["switches"], "lamp");
    for (_, g) in doc["subscenes"].as_object_mut().unwrap() {
        remove(&mut g["set"], "sub_b");
    }
    let mut single = dial(&doc);
    single.open_picker();
    assert!(!single.snapshot(0).switch_picker.unwrap().multiple);
    single.apply_test(Fault::Slow, 1);
    assert!(single.snapshot(1).plug_test == "Plug A slow");

    for key in [
        "switches",
        "subscenes",
        "new_scene_defaults",
        "all_off",
        "receiver_guard",
    ] {
        remove(&mut doc, key);
    }
    for scene in doc["scenes"].as_array_mut().unwrap() {
        remove(scene, "after_route");
    }
    let mut bare = dial(&doc);
    bare.open_picker();
    assert!(bare.snapshot(1).switch_picker.is_none());
    assert!(bare.snapshot(1).plug_test.is_empty());
    bare.press(Key::Off, 2);
    assert!(bare.run.host.status().command.device() == Device::Receiver);
}

fn outage(mut cfg: Config) {
    cfg.initial = 2;
    cfg.max_attempts = 1;
    cfg.timeout = 500;
    cfg.plan.roles.switches.push(Switch {
        id: "amp".into(),
        label: "Auxiliary amp".into(),
        ..Default::default()
    });
    cfg.targets[2].switches.after_route.push(Target {
        slot: 2,
        on: true,
        required: true,
        ..Default::default()
    });
    let mut room = Dial::new(Arc::new(cfg), 0);
    room.devices.set_fault(Fault::Offline, 2);
    room.press(Key::Scene2, 100);
    assert!(
        room.run.host.status().phase == Phase::Missing
            && room
                .run
                .host
                .status()
                .command
                .outlet()
                .is_some_and(|o| o.slot == 2)
    );
    room.press(Key::Play, 150);
    assert!(!room.run.host.playing(150));
    room.tick(600);
    assert!(room.run.host.status().phase == Phase::Failed);
    room.turn(1, 620);
    room.tick(695);
    room.tick(820);
    let face = room.snapshot(820).face;
    assert!(face.controls.volume && face.volume == "-31.5");
    assert!(face.controls.playback && face.active == Scene::Shield);
    assert!(face.notice == "Auxiliary amp timed out");
}

fn late_input(mut cfg: Config) {
    let mut changed = Dial::new(Arc::new(cfg.clone()), 0);
    changed.press(Key::Scene3, 10);
    changed.press(Key::Scene2, 100);
    changed.press(Key::Scene1, 200); // The intermediate Shield goal must never run.
    assert!(changed.run.host.status().phase == Phase::Finishing);
    changed.tick(760);
    assert!(changed.run.host.target.input == "Blu-ray" && changed.run.host.status().attempt == 1);
    changed.tick(885);
    assert!(changed.snapshot(885).face.source == "Blu-ray");

    // A timed-out write can still land. Observe it, but wait for a manual retry.
    cfg.timeout = 125;
    cfg.max_attempts = 1;
    let mut lost = Dial::new(Arc::new(cfg.clone()), 0);
    lost.press(Key::Scene3, 10);
    lost.press(Key::Scene2, 100);
    lost.tick(225);
    assert!(lost.snapshot(225).retry && !lost.snapshot(225).face.controls.playback);
    lost.tick(760);
    assert!(lost.devices.avr.zone.input == "CBL/SAT" && lost.snapshot(760).retry);
    assert!(lost.run.retry(800));
    lost.tick(800);
    assert!(lost.run.host.target.input == "Media Player");
    lost.tick(925);
    assert!(
        lost.run.host.status().phase == Phase::Ready && lost.snapshot(925).face.source == "Shield"
    );
}

fn playback_clock(mut cfg: Config) {
    cfg.initial = 0;
    let cfg = Arc::new(cfg);
    for ticks in [false, true] {
        let mut player = Dial::new(cfg.clone(), 0);
        player.press(Key::Scene4, 0);
        player.tick(125);
        player.tick(250); // Bluetooth confirmed, playback starts here.
        if ticks {
            player.tick(500);
        }
        player.press(Key::Play, 1250);
        assert!(player.snapshot(1250).face.time() == "-3:55");
        if ticks {
            player.tick(10000);
        }
        let mut face = player.face.clone();
        HomeReadings::default().show(&mut face, &player.run, &player.devices.avr, 10999);
        assert_eq!(face.time().is_empty(), !ticks);
        player.tick(11000); // Refresh the receiver after the long pause.
        player.press(Key::Play, 11000);
        assert!(player.snapshot(11000).face.time() == "-3:55");
        if ticks {
            player.tick(12500);
        }
        player.press(Key::Next, 13000);
        player.tick(13000);
        assert!(player.snapshot(13000).face.time() == "-3:56");
    }
}

fn inputs(cfg: &Arc<Config>) {
    assert!(on_rim(CX + 250, CY) && !on_rim(CX + 220, CY));
    let mut drag = Drag::begin(CX - 250, CY + 14);
    assert!(drag.update(CX - 250, CY - 14) == 1);
    assert!(drag.update(CX - 250, CY + 16) == -1);
    drag = Drag::begin(CX + 250, CY);
    assert!(drag.update(CX + 250, CY + 18) == 0);
    assert!(drag.update(CX + 1, CY) == 0 && drag.update(CX - 1, CY) == 0);
    assert!(drag.update(CX - 250, CY) == 0);
    assert!(drag.update(CX - 250, CY - 18) == 0); // Discard the previous partial step.
    assert!(drag.update(CX - 250, CY - 30) == 1);
    let mut room = Dial::new(cfg.clone(), 0);
    let mut now = 60000;
    room.tick(now);
    now += 1;
    room.turn(1, now);
    assert!(room.power.screen == Screen::Awake && room.face.volume == "--");
    now += 125;
    room.tick(now);
    assert!(room.face.volume == "-32.0");
    now += 125;
    room.tick(now);
    assert!(room.face.volume == "-31.5");
    now += 1;
    room.turn(1000, now);
    now += 125;
    room.tick(now); // Dispatch the bounded request.
    now += 125;
    room.tick(now); // Read it back.
    assert!(room.face.volume == "-28.5");
    now += 1;
    room.turn(-1000, now);
    now += 125;
    room.tick(now);
    now += 125;
    room.tick(now);
    assert!(room.face.volume == "-31.5");
    now += 1;
    room.press(Key::Play, now);
    assert!(!room.face.playing);
    now += 1;
    room.press(Key::Mute, now);
    assert!(!room.face.muted);
    now += 125;
    room.tick(now);
    assert!(room.face.muted);
    now += 1;
    room.press(Key::Scene4, now);
    now += 1;
    room.press(Key::Next, now);
    assert!(room.face.time().is_empty());
    now += 125;
    room.tick(now);
    now += 125;
    room.tick(now);
    assert!(room.face.detail == "Night Train");
    now += 1;
    room.press(Key::Next, now);
    assert!(room.face.detail == "Blue Hour");
    now += 1;
    room.press(Key::Previous, now);
    assert!(room.face.detail == "Night Train");
    now += 125;
    room.tick(now);
    assert!(room.snapshot(now).note == "Up next   Blue Hour");
}

fn linked_tv(rig: &mut Rig<'_>, mut cfg: Config) {
    cfg.initial = cfg.scene_index("shield").unwrap();
    let mut room = Dial::create(
        Arc::new(cfg),
        0,
        Options {
            link: TvLink::Standby,
            ..Default::default()
        },
        None,
    );
    room.press(Key::Scene4, 1);
    room.tick(126);
    room.tick(251);
    let lead = room.snapshot(251);
    assert!(lead.status == "TV off in 3 s" && lead.face.notice == lead.status);
    assert!(
        lead.face.controls.volume && !lead.face.controls.playback && lead.face.time().is_empty()
    );
    assert!(lead.rows[3].1 == "Off  /  Off");
    rig.capture(&lead, "tv-standby");

    room.tick(3251);
    assert!(room.run.host.status().command.device() == Device::Tv);
    assert!(!room.snapshot(3251).face.controls.volume);
    room.press(Key::Scene2, 3300); // Replaced after the TV accepted standby.
    assert!(room.run.host.status().phase == Phase::Finishing);
    assert!(!room.snapshot(3300).face.controls.playback);
    room.turn(6, 3310);
    room.tick(3376);
    assert!(
        room.run.host.seen.receiver.at(3376) == P::Off && room.run.host.seen.tv.at(3376) == P::Off
    );
    room.tick(3501);
    assert!(
        room.run.host.seen.tv.at(3501) == P::On && room.run.host.seen.receiver.at(3501) == P::Off
    );
    room.tick(3626);
    assert!(room.snapshot(3626).face.volume == "-32.0");
    assert!(
        room.run.host.status().phase == Phase::Settling && room.run.host.status().remaining == 3000
    );
    for t in (3751..=6876).step_by(125) {
        room.tick(t);
    }
    assert!(
        room.run.host.status().phase == Phase::Ready
            && room.snapshot(6876).face.active == Scene::Shield
    );
}

fn scene_audio(rig: &mut Rig<'_>, mut example: Json) {
    example["scenes"][2]["input"] = json!("SAT/CBL");
    example["scenes"][3]["audio"]["compression"] = json!("high");
    let mut room = dial(&example);
    room.press(Key::Mute, 1);
    room.press(Key::Scene3, 10);
    room.tick(600); // The simulated route has not changed yet.
    assert!(room.devices.avr.zone.input == "Media Player");
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Off));
    room.tick(760);
    assert!(room.devices.avr.zone.input == "CBL/SAT");
    assert!(room.snapshot(760).status == "Setting Compression");
    room.tick(885);
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Low));
    assert!(room.devices.avr.signal.as_ref().unwrap().dynamic_volume == Some(DynamicVolume::Off));
    room.tick(1010);
    assert!(room.devices.avr.signal.as_ref().unwrap().dynamic_volume == Some(DynamicVolume::Light));
    assert!(room.snapshot(1010).face.muted && room.snapshot(1010).face.volume == "-32.0");
    room.press(Key::Mute, 1011);
    rig.capture(&room.snapshot(1011), "scene-audio");

    room.press(Key::Scene1, 1100);
    room.tick(1225); // The compression command has already been submitted.
    room.press(Key::Scene4, 1250);
    room.tick(1375);
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Medium));
    for t in (1500..=1875).step_by(125) {
        room.tick(t);
    }
    assert!(room.devices.avr.zone.mode == "Stereo");
    assert!(room.devices.avr.signal.as_ref().unwrap().dynamic_volume == Some(DynamicVolume::Off));
    assert!(
        room.devices
            .avr
            .signal
            .as_ref()
            .unwrap()
            .compression
            .is_none()
    );
    assert!(room.snapshot(1875).note == "Compression unavailable");
    assert!(room.snapshot(1875).status == "Playing");
    example["scenes"][0]["audio"]["volume"] = json!("-20");
    assert!(Config::parse(&example).is_err());
}
pub fn check(rig: &mut Rig<'_>, cfg: &Arc<Config>, example: &Json) {
    targets(example.clone());
    join_playback(cfg.as_ref().clone());
    fresh_reports(cfg);
    diagnostics(example.clone());
    outage(cfg.as_ref().clone());

    let mut doc = example.clone();
    doc["scene_worker"] = json!({"max_attempts":2,"timeout_ms":500});
    let changed = Config::parse(&doc).unwrap();
    assert_eq!((changed.max_attempts, changed.timeout), (2, 500));
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = json!(750);
    assert_eq!(
        Config::parse(&doc).unwrap().targets[1].switches.after_route[0].receiver_on_ms,
        750
    );
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = json!(-1);
    assert!(Config::parse(&doc).is_err());
    assert_eq!(
        (cfg.policy.dark_after, cfg.policy.sleep_after),
        (60000, 14400000)
    );
    for link in TvLink::ALL {
        pairs(cfg.as_ref().clone(), link);
    }
    transitions(cfg.as_ref().clone());
    inputs(cfg);
    late_input(cfg.as_ref().clone());
    playback_clock(cfg.as_ref().clone());
    scene_audio(rig, example.clone());
    rig.capture(&faults(cfg), "scene-hold");
    assert_eq!(rig.tap(830, 580), Tap::Tool(Tool::Retry));
    linked_tv(rig, cfg.as_ref().clone());
}

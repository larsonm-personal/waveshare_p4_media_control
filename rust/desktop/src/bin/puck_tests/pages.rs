//! Navigation, wake and save behavior at the touch surface.
use super::*;
use denon_client::Compression;
use puck_config::{
    settings,
    wheel::{self, SwitchLink},
};
use puck_panel::Fitter;
use puck_panel::Fonts;
use puck_panel::lvgl::Metrics;
use puck_policy::scene::MAX_AGE;
use puck_room::{Phase, Power as P};
use puck_sim::{Fault, Options};
use std::{cell::Cell, rc::Rc};

pub(super) fn press(
    rig: &mut Rig<'_>,
    room: &mut Dial,
    now: &mut u64,
    x: i32,
    y: i32,
    expected: Key,
) {
    rig.render(&room.snapshot(*now));
    let key = rig.key(CX + x, CY + y);
    assert_eq!(
        key, expected,
        "tap ({x},{y}) on {:?} at {}",
        room.face.view, now
    );
    *now += 1;
    room.press(key, *now);
}
fn page_changes(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut room = demo(cfg);
    rig.render(&room.snapshot(0));
    assert!(rig.key(CX, CY - 178) == Key::Mute && rig.key(CX, CY + 177) == Key::Scenes);
    assert!(rig.key(CX - 178, CY) == Key::Previous && rig.key(CX + 178, CY) == Key::Next);
    assert!(rig.key(CX - 233, CY - 233) == Key::None);
    assert!(rig.display.hover(710, 480) && !rig.display.hover(711, 480));
    assert!(
        rig.tap(710, 480) == Tap::Tool(Tool::Motion)
            && rig.tap(710, 580) == Tap::Tool(Tool::PlugTest)
    );
    assert!(rig.tap(830, 580) == Tap::None); // Disabled retry.
    assert!(rig.tap(783, 480) == Tap::None); // Between buttons.
    room.open_picker();
    rig.capture(&room.snapshot(0), "switch-picker");
    assert!(
        rig.tap(710, 425) == Tap::Tool(Tool::PrevSwitch)
            && rig.tap(860, 425) == Tap::Tool(Tool::NextSwitch)
    );
    assert!(
        rig.tap(710, 479) == Tap::Tool(Tool::SwitchFault(Fault::Normal))
            && rig.tap(860, 479) == Tap::Tool(Tool::SwitchFault(Fault::Slow))
    );
    assert!(
        rig.tap(710, 533) == Tap::Tool(Tool::SwitchFault(Fault::Offline))
            && rig.tap(860, 533) == Tap::Tool(Tool::SwitchFault(Fault::Stale))
    );
    assert!(
        rig.tap(710, 587) == Tap::Tool(Tool::SwitchFault(Fault::Stuck))
            && rig.tap(860, 587) == Tap::Tool(Tool::ClosePicker)
    );
    room.selection = None;

    room.power.screen = Screen::Dark;
    room.face.screen = Screen::Dark;
    rig.render(&room.snapshot(1));
    let wake = rig.tap(CX, CY);
    assert!(wake.dial_key() == Key::Wake);
    room.press(wake.dial_key(), 2);
    assert!(
        room.snapshot(2).face.screen == Screen::Awake && room.snapshot(2).face.view == View::Home
    );
    rig.render(&room.snapshot(2));
    assert!(rig.key(CX, CY) == Key::Play);
    room.press(rig.key(CX, CY + 177), 3);
    rig.render(&room.snapshot(3));
    assert!(rig.key(CX, CY) == Key::Off);
    assert!(
        rig.key(CX - 103, CY - 103) == Key::Scene1 && rig.key(CX + 103, CY - 103) == Key::Scene2
    );
    assert!(
        rig.key(CX - 103, CY + 103) == Key::Scene3 && rig.key(CX + 103, CY + 103) == Key::Scene4
    );

    let mut asleep = room.snapshot(3);
    asleep.face.screen = Screen::Asleep;
    rig.render(&asleep);
    assert!(rig.key(CX, CY) == Key::None && rig.tap(830, 480) == Tap::Tool(Tool::Power));
}

fn mode_controls(rig: &mut Rig<'_>, source: &Json) {
    let mut doc = source.clone();
    let pages = &mut doc["pages"];
    pages["scenes"]["retry"] = json!("none");
    for (name, a, b) in [("receiver", "left", "bottom"), ("remote", "left", "right")] {
        let left = pages[name][a].take();
        pages[name][a] = pages[name][b].take();
        pages[name][b] = left;
    }
    pages["step"]["arm"] = json!("none");
    pages["step"]["regions"]["bottom"]["angle"] = json!([145, 200]);
    pages["remote"]["active"] = json!("none");
    pages["observer"]["bottom"] = json!("none");
    let mut face = Face {
        pages: Config::parse(&doc).unwrap().pages.bindings,
        ..Default::default()
    };
    let mut tap = |face: &Face, x, y| {
        rig.render(&Dashboard {
            face: face.clone(),
            ..Default::default()
        });
        rig.key(CX + x, CY + y)
    };
    face.view = View::Scenes;
    face.can_retry_off = true;
    assert!(tap(&face, 0, 0) == Key::None);
    face.can_turn_off = true;
    face.can_retry_off = false;
    assert!(tap(&face, 0, 0) == Key::Off);

    face.view = View::Home;
    face.volume_only = true;
    assert!(tap(&face, -178, 0) == Key::ScreenOff && tap(&face, 0, 178) == Key::None);
    face.controls.volume = true;
    assert!(tap(&face, 0, 178) == Key::Quieter);
    face.volume_only = false;

    face.view = View::Step;
    face.controls.volume = false;
    face.step_action = Key::ArmStep;
    assert!(tap(&face, 0, -178) == Key::None && tap(&face, 0, 178) == Key::None);
    face.controls.volume = true;
    face.step_action = Key::CancelStep;
    assert!(tap(&face, 0, -178) == Key::CancelStep && tap(&face, 0, 178) == Key::Quieter);
    assert!(tap(&face, -110, 125) == Key::None);

    face.view = View::Remote;
    face.remote = RemoteState::Active;
    assert!(tap(&face, -178, 0) == Key::None && tap(&face, 0, 178) == Key::Back);
    face.controls.playback = true;
    assert!(
        tap(&face, -178, 0) == Key::Next
            && tap(&face, 178, 0) == Key::Previous
            && tap(&face, 0, 0) == Key::None
    );
    face.view = View::Home;
    face.observer = "Read only".into();
    face.observer_settings = true;
    assert!(tap(&face, 0, 178) == Key::None && tap(&face, 0, 0) == Key::None);
    Arc::make_mut(&mut face.pages).observer.bottom = Key::Settings;
    face.observer_settings = false;
    assert!(tap(&face, 0, 178) == Key::None);
    face.view = View::Playback;
    assert!(tap(&face, 0, 178) == Key::None && tap(&face, 0, 0) == Key::None);
}

fn switch_preview(rig: &mut Rig<'_>) {
    let mut doc = Json::parse(include_bytes!(
        "../../../../../docs/examples/switch-scenes.proposal.json"
    ))
    .unwrap();
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = json!("switch.private_outlet");
    doc["home_assistant"]["subwoofers"] = json!(["switch.observer_only"]);
    let cfg = Arc::new(puck_tools::settings::parse(&doc).unwrap());
    assert!(cfg.switches()[0].id == "lamp" && cfg.switches()[1].id == "sub_a");
    assert_eq!(
        cfg.switch_links,
        [
            SwitchLink::Unlinked,
            SwitchLink::Linked,
            SwitchLink::Unlinked
        ]
    );
    assert!(
        !wheel::shareable(&doc)
            .unwrap()
            .to_string()
            .contains("private_outlet")
    );
    let mut room = demo(&cfg);
    let mut now = 0;
    now += 1;
    room.press(Key::Settings, now);
    now += 1;
    room.turn(-10, now);
    press(rig, &mut room, &mut now, 0, 90, Key::Switches);
    let roles = room.snapshot(now).face.menu;
    assert!(
        roles.rows[0].note == "lamp  /  Unlinked" && roles.rows[1].note == "sub_a  /  Link saved"
    );
    assert!(roles.rows[2].note == "sub_b  /  Unlinked");
    rig.capture(&room.snapshot(now), "switch-roles");
    press(rig, &mut room, &mut now, 0, -90, Key::Row1);
    let lamp = room.snapshot(now).face;
    assert!(lamp.menu.title == "Reading lamp" && lamp.list.count == 2);
    assert!(lamp.menu.rows[1].title == "Blu-ray" && lamp.menu.rows[1].note == "Off before setup");
    press(rig, &mut room, &mut now, 0, -30, Key::Row2);
    assert!(room.snapshot(now).face.menu.rows[1].title == "Lamp off");
    assert!(room.snapshot(now).face.menu.rows[1].note == "Off before setup  /  Optional");
    rig.capture(&room.snapshot(now), "switch-optional");
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    press(rig, &mut room, &mut now, 0, -30, Key::Row2);
    assert!(room.snapshot(now).face.menu.rows[0].note == "Switch state  /  Link saved");
    press(rig, &mut room, &mut now, 0, -90, Key::None);
    rig.capture(&room.snapshot(now), "switch-uses");
    now += 1;
    room.turn(-1, now);
    press(rig, &mut room, &mut now, 0, 90, Key::Row4);
    assert!(room.snapshot(now).face.menu.title == "Shield");
    assert!(room.snapshot(now).face.menu.rows[1].note == "On after routing  /  Required");
    rig.capture(&room.snapshot(now), "switch-route");
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    assert!(room.snapshot(now).face.list.first == 1);
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    press(rig, &mut room, &mut now, 0, 178, Key::Back);
    assert!(
        room.snapshot(now).face.view == View::Settings && room.snapshot(now).face.list.first == 3
    );
    doc["home_assistant"]["switches"]["sub_b"]["entity_id"] = json!("switch.private_outlet");
    let mut invalid = dial(&doc);
    invalid.press(Key::Settings, 1);
    invalid.press(Key::Switches, 2);
    assert!(invalid.snapshot(3).face.menu.rows[1].note == "sub_a  /  Check links");
}

fn display_preferences(rig: &mut Rig<'_>, mut example: Json) {
    let count = Rc::new(Cell::new(0));
    let writes = count.clone();
    let saved = Rc::new(Cell::new(None));
    let record = saved.clone();
    let write = move |s: &Settings| {
        count.set(count.get() + 1);
        if count.get() == 1 {
            return false;
        }
        record.set(Some(*s));
        true
    };
    let cfg = Arc::new(Config::parse(&example).unwrap());
    let mut room = Dial::create(
        cfg,
        0,
        Options {
            display: Some(Box::new(write)),
            ..Default::default()
        },
        None,
    );
    let mut now = 0;
    now += 1;
    room.press(Key::Settings, now);
    rig.capture(&room.snapshot(now), "settings-start");
    press(rig, &mut room, &mut now, 0, -90, Key::ScreenTimeout);
    press(rig, &mut room, &mut now, 0, 30, Key::TimeDisplay);
    now += 1;
    room.turn(-9, now);
    press(rig, &mut room, &mut now, 0, -90, Key::VolumeTicks);
    press(rig, &mut room, &mut now, 0, 30, Key::VideoInfo);
    now += 1;
    room.turn(-3, now);
    rig.capture(&room.snapshot(now), "settings-save");
    // A swipe starting on Save must scroll without writing.
    assert!(rig.display.touch(CX, CY + 90, true).dial_key() == Key::None);
    assert!(rig.display.touch(CX, CY + 30, true).dial_key() == Key::ScrollDown);
    assert!(rig.display.touch(CX, CY + 30, false).dial_key() == Key::None);
    assert!(writes.get() == 0 && room.snapshot(now).face.display_save == DisplaySave::Ready);
    press(rig, &mut room, &mut now, 0, 90, Key::SaveDisplay);
    assert!(
        room.snapshot(now).face.display_save == DisplaySave::Failed
            && !room.snapshot(now).face.settings.show_video
    );
    rig.capture(&room.snapshot(now), "settings-retry");
    press(rig, &mut room, &mut now, 0, 90, Key::SaveDisplay);
    assert!(room.snapshot(now).face.display_save == DisplaySave::Saved);
    rig.capture(&room.snapshot(now), "settings-saved");
    assert!(rig.key(CX, CY + 90) == Key::None);
    press(rig, &mut room, &mut now, 0, -90, Key::AudioInfo);
    assert!(writes.get() == 2 && room.snapshot(now).face.display_save == DisplaySave::Ready);
    wheel::merge(
        &mut example["display"],
        settings::write(&saved.get().unwrap()),
    );
    let preview = dial(&example);
    let home = preview.snapshot(0).face;
    assert!(home.time() == "34:07" && home.settings.dark_after == 120000);
    assert!(!home.settings.volume_ring && home.settings.show_audio && !home.settings.show_video);
    assert!(home.display_save == DisplaySave::Hidden && home.list.count == 7);
}

fn navigation(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut room = demo(cfg);
    let mut now = 1;
    let start = room.snapshot(now).face;
    assert!(
        start.view == View::Home && start.active == Scene::Shield && start.percentage() == Some(37)
    );
    assert!(start.audio == "TrueHD  /  Atmos" && start.video == "HEVC  2160p  Dolby Vision");
    press(rig, &mut room, &mut now, 0, 0, Key::Play);
    assert!(!room.snapshot(now).face.playing);
    press(rig, &mut room, &mut now, 0, 177, Key::Scenes);
    press(rig, &mut room, &mut now, 0, 177, Key::Settings);
    rig.capture(&room.snapshot(now), "settings");
    assert!(rig.tap(710, 420) == Tap::None && rig.tap(830, 420) == Tap::Tool(Tool::ScrollDown));
    press(rig, &mut room, &mut now, 0, -90, Key::ScreenTimeout);
    press(rig, &mut room, &mut now, 0, -30, Key::SleepTimeout);
    press(rig, &mut room, &mut now, 0, 30, Key::TimeDisplay);
    let changed = room.snapshot(now).face;
    assert!(changed.settings.dark_after == 120000 && changed.settings.sleep_after == 28800000);
    assert!(changed.time() == "34:07" && changed.percentage() == start.percentage());

    // Drag starts on a switch. Neither that switch nor the row under the release should change.
    rig.render(&room.snapshot(now));
    assert!(rig.display.touch(CX, CY + 90, true).dial_key() == Key::None);
    let moved = rig.display.touch(CX, CY + 35, true);
    assert!(moved.dial_key() == Key::ScrollDown);
    now += 1;
    room.press(moved.dial_key(), now);
    rig.render(&room.snapshot(now));
    assert!(rig.display.touch(CX, CY + 35, false).dial_key() == Key::None);
    assert!(
        room.snapshot(now).face.list.first == 1 && room.snapshot(now).face.settings.volume_ring
    );
    // One coalesced move must scroll as far as several smaller ones. Holding
    // or releasing at the same point must not add another step or a tap.
    assert!(rig.display.touch(CX, CY + 90, true).dial_key() == Key::None);
    let fast = rig.display.touch(CX, CY - 80, true);
    assert!(fast == Tap::Scroll(std::num::NonZeroI32::new(-4).unwrap()));
    assert!(rig.display.touch(CX, CY - 80, true).dial_key() == Key::None);
    assert!(rig.display.touch(CX, CY - 80, false).dial_key() == Key::None);
    now += 1;
    room.turn(-20, now);
    assert!(room.snapshot(now).face.list.first == room.snapshot(now).face.list.last());
    press(rig, &mut room, &mut now, 0, -30, Key::AudioInfo);
    press(rig, &mut room, &mut now, 0, 30, Key::VideoInfo);
    press(rig, &mut room, &mut now, 0, -30, Key::AudioInfo);
    let formats = room.snapshot(now).face;
    assert!(formats.settings.show_audio && !formats.settings.show_video);
    rig.capture(&room.snapshot(now), "settings-scrolled");
    assert!(rig.tap(710, 420) == Tap::Tool(Tool::ScrollUp) && rig.tap(830, 420) == Tap::None);
    now += 1;
    room.turn(20, now);
    assert!(
        room.snapshot(now).face.list.first == 0 && room.snapshot(now).face.volume == start.volume
    );

    // A held wake contact cannot scroll the newly visible list.
    room.power.screen = Screen::Dark;
    room.face.screen = Screen::Dark;
    rig.render(&room.snapshot(now));
    let wake = rig.display.touch(CX, CY + 90, true);
    assert!(wake.dial_key() == Key::Wake);
    now += 1;
    room.press(wake.dial_key(), now);
    rig.render(&room.snapshot(now));
    assert!(
        rig.display.touch(CX, CY, true).dial_key() == Key::None
            && rig.display.touch(CX, CY, false).dial_key() == Key::None
    );
    assert!(
        room.snapshot(now).face.settings.volume_ring && room.snapshot(now).face.list.first == 0
    );
    press(rig, &mut room, &mut now, 0, 90, Key::VolumeTicks);
    press(rig, &mut room, &mut now, 0, 177, Key::PageBack);
    assert_eq!(room.snapshot(now).face.view, View::Scenes);
    press(rig, &mut room, &mut now, 0, -177, Key::Home);
    let home = room.snapshot(now).face;
    assert!(home.view == View::Home && !home.settings.volume_ring && !home.settings.show_video);
    assert!(home.time() == changed.time() && !home.playing && home.volume == start.volume);
    rig.capture(&room.snapshot(now), "home-options");
    press(rig, &mut room, &mut now, 0, 0, Key::Play);
    assert!(room.snapshot(now).face.playing);
    press(rig, &mut room, &mut now, 0, 177, Key::Scenes);
    press(rig, &mut room, &mut now, -103, -103, Key::Scene1);
    room.tick(now + 125);
    let disc = room.snapshot(now + 125).face;
    assert!(disc.view == View::Home && disc.source == "Blu-ray" && disc.audio == "DTS-HD MA");

    let mut idle = demo(&starting_at(cfg, 0));
    idle.press(Key::Settings, 1);
    idle.turn(-1, 2);
    assert!(idle.snapshot(2).face.list.position() == 20 && idle.snapshot(2).status == "Room off");
    idle.press(Key::Home, 3);
    let idle_map = probe(&idle.snapshot(3).face);
    assert!(idle_map.at(233, 233) == Key::None && idle_map.at(233, 410) == Key::Scenes);
}

fn settle(room: &mut Dial, now: &mut u64) -> Dashboard {
    for _ in 0..40 {
        if room.run.host.status().phase == Phase::Ready {
            break;
        }
        *now += 125;
        room.tick(*now);
    }
    assert_eq!(room.run.host.status().phase, Phase::Ready);
    room.snapshot(*now)
}
fn tiles(rig: &mut Rig<'_>) {
    let example = Json::parse(include_bytes!(
        "../../../../../docs/examples/shield-presets.json"
    ))
    .unwrap();
    let mut room = dial(&example);
    let mut now = 0;
    room.press(Key::Play, now); // Pause so both Home frames show the same position.
    now += 1;
    room.press(Key::Scenes, now);
    let start = room.snapshot(now);
    let tiles = &start.face.scene_tiles;
    assert!(tiles[0].label == "Late night" && !tiles[0].selected);
    assert!(tiles[1].label == "Cinema" && !tiles[1].selected);
    assert!(
        start.face.controls.playback
            && start.face.active == Scene::Shield
            && start.face.preset.is_empty()
    );
    rig.render(&start);
    assert!(rig.key(CX - 103, CY + 103) == Key::Scene3 && rig.key(CX + 103, CY + 103) == Key::None);
    now += 1;
    room.press(rig.key(CX - 103, CY - 103), now);
    assert!(room.face.view != View::Scenes);
    let night = settle(&mut room, &mut now);
    assert!(
        room.run.host.seen.switches[0].at(now) == P::Off
            && room.run.host.seen.switches[1].at(now) == P::Off
    );
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::High));
    assert!(scenes::player(&room, now) == Scene::Shield);
    assert!(
        night.face.source == "Shield"
            && night.face.preset == "Late night"
            && night.face.notice.is_empty()
    );
    rig.capture(&night, "preset-night");
    assert!(rig.key(CX, CY) == Key::Play && rig.key(CX, CY + 177) == Key::Scenes);
    now += 1;
    room.press(Key::Scenes, now);
    let end = room.snapshot(now);
    assert!(end.face.scene_tiles[0].selected && !end.face.scene_tiles[1].selected);
    rig.render(&end);
    assert!(rig.key(CX, CY) == Key::Off);
    now += 1;
    room.press(rig.key(CX + 103, CY - 103), now);
    assert!(
        room.run.host.status().phase == Phase::Settling
            && room.snapshot(now).face.preset.is_empty()
    );
    let movie = settle(&mut room, &mut now);
    assert!(now >= 3000); // Audio on requires three seconds of receiver uptime.
    assert!(
        room.run.host.seen.switches[0].at(now) == P::On
            && room.run.host.seen.switches[1].at(now) == P::On
    );
    assert!(room.devices.avr.signal.as_ref().unwrap().compression == Some(Compression::Off));
    assert!(movie.face.source == "Shield" && movie.face.preset == "Cinema");
    assert!(!movie.face.playing && movie.face.time() == night.face.time());
    assert!(movie.face.audio == night.face.audio && movie.face.video == night.face.video);
    assert!(!movie.face.scene_tiles[0].selected && movie.face.scene_tiles[1].selected);
    rig.capture(&movie, "preset-cinema");

    now += 1;
    room.press(Key::Scenes, now);
    rig.render(&room.snapshot(now));
    now += 1;
    room.press(rig.key(CX - 103, CY + 103), now);
    assert!(room.snapshot(now).face.preset.is_empty());
    let disc = settle(&mut room, &mut now).face;
    assert!(disc.source == "Blu-ray" && disc.preset == "Blu-ray" && disc.scene_tiles[2].selected);
    now += 1;
    room.press(Key::Scene1, now);
    let back = settle(&mut room, &mut now).face;
    assert!(back.preset == "Late night" && !back.playing && back.time() == night.face.time());
    room.describe(now + MAX_AGE);
    assert!(room.snapshot(now + MAX_AGE).face.preset.is_empty());
}

fn change(room: &mut Dial, now: &mut u64, steps: i32) {
    *now += 1;
    room.turn(steps, *now);
    *now += 75;
    room.tick(*now);
    *now += 125;
    room.tick(*now);
}

fn custom(rig: &mut Rig<'_>, mut example: Json) {
    example["pages"]["home"] =
        json!({"top":"scenes","right":"mute","bottom":"next","left":"previous"});
    let scenes = example["scenes"].take();
    example["scenes"] = json!([scenes[2], scenes[0], scenes[3], scenes[1]]);
    example["demo"]["volume"] = json!({"min_db":-65.0,"max_db":-35.5});
    let sample = wheel::shareable(&example).unwrap();
    if let Some(dir) = &rig.out {
        fs::write(dir.join("dial-preview.json"), format!("{sample:#}\n")).unwrap();
    }
    let mut room = dial(&sample);
    let start = room.snapshot(0);
    assert!(start.face.volume == "-35.5" && start.face.level == 100);
    assert!(start.face.notice == "Maximum volume");
    rig.capture(&start, "custom-limit");
    let mut now = 0;
    change(&mut room, &mut now, -1000);
    assert!(room.snapshot(now).face.volume == "-38.5"); // One batch is at most 3 dB.
    for _ in 0..9 {
        change(&mut room, &mut now, -1000);
    }
    assert!(room.snapshot(now).face.volume == "-65.0" && room.snapshot(now).face.level == 0);
    assert!(room.snapshot(now).face.notice == "Minimum volume");
    for _ in 0..10 {
        change(&mut room, &mut now, 1000);
    }
    assert!(room.snapshot(now).face.volume == "-35.5");
    change(&mut room, &mut now, -6);
    change(&mut room, &mut now, -4);
    assert!(room.snapshot(now).face.volume == "-40.5" && room.snapshot(now).face.notice.is_empty());

    rig.capture(&room.snapshot(now), "custom-player");
    assert!(sample["pages"]["home"]["top"]["page"] == "scenes");
    assert!(rig.key(CX, CY - 178) == Key::Scenes && rig.key(CX, CY + 177) == Key::Next);
    assert!(rig.key(CX - 178, CY) == Key::Previous && rig.key(CX + 178, CY) == Key::Mute);
    now += 1;
    room.press(rig.key(CX, CY), now);
    assert!(!room.snapshot(now).face.playing);

    now += 1;
    room.press(rig.key(CX, CY - 178), now);
    rig.capture(&room.snapshot(now), "custom-scenes");
    assert!(rig.key(CX, CY) == Key::Off);
    let tiles = room.snapshot(now).face.scene_tiles;
    assert!(tiles[0].label == "Roku" && tiles[1].label == "Blu-ray" && tiles[2].label == "Phone");
    assert!(tiles[3].label == "Shield" && !tiles[3].selected);
    assert!(
        rig.key(CX + 103, CY - 103) == Key::Scene2 && rig.key(CX + 103, CY + 103) == Key::Scene4
    );
    assert!(rig.key(CX - 103, CY + 103) == Key::Scene3);
    now += 1;
    room.press(rig.key(CX - 103, CY - 103), now);
    let pending = room.snapshot(now);
    assert!(pending.face.audio == "Switching to Roku");
    rig.render(&pending);
    assert!(rig.key(CX, CY - 178) == Key::Scenes && rig.key(CX, CY + 177) == Key::None);
    now += 1;
    room.press(rig.key(CX + 178, CY), now);
    assert!(!room.snapshot(now).face.muted);
    now += 125;
    room.tick(now);
    assert!(room.snapshot(now).face.muted);
    now += 625;
    room.tick(now);
    rig.render(&room.snapshot(now));
    assert!(room.snapshot(now).face.source == "Roku" && rig.key(CX, CY) == Key::Play);
}

fn confirmed_display(rig: &mut Rig<'_>, cfg: &Arc<Config>) {
    let mut room = demo(cfg);
    let first = room.snapshot(0);
    assert!(first.face.controls.playback && first.face.source == "Shield");
    room.press(Key::Play, 10);
    let paused = room.snapshot(100);
    assert!(paused.status == "Paused" && paused.face.time() == first.face.time());
    rig.capture(&paused, "paused");

    room.press(Key::Scene3, 200);
    let pending = room.snapshot(300);
    assert!(pending.face.source == "Media Player" && pending.face.audio == "Switching to Roku");
    assert!(
        pending.face.detail == "Attempt 1 of 3" && pending.face.notice == "Waiting for Denon input"
    );
    assert!(
        pending.face.time().is_empty() && pending.face.progress.is_none() && !pending.face.playing
    );
    assert!(pending.rows[2].1 == "Waiting" && !pending.note.contains("Chapter"));
    let pending_taps = probe(&pending.face);
    assert!(pending_taps.at(233, 55) == Key::Mute && pending_taps.at(233, 233) == Key::None);
    assert!(pending_taps.at(233, 410) == Key::Scenes && pending_taps.at(410, 233) == Key::None);
    rig.capture(&pending, "source-pending");
    room.press(Key::Next, 310);
    room.press(Key::Play, 320);
    room.turn(1, 330);
    room.press(Key::Scene2, 340); // The earlier Roku request is still on the wire.
    let switching_back = room.snapshot(341);
    assert!(!switching_back.face.controls.playback && switching_back.face.controls.volume);
    assert!(
        switching_back.face.time().is_empty()
            && switching_back.face.notice == "Prior request pending"
    );
    rig.capture(&switching_back, "scene-replaced");
    assert!(rig.key(CX, CY) == Key::None && rig.key(CX, CY - 178) == Key::Mute);
    room.press(Key::Play, 350);
    room.tick(950);
    assert!(room.devices.avr.zone.input == "CBL/SAT" && !room.snapshot(950).face.controls.playback);
    room.tick(1075);
    let restored = room.snapshot(1075);
    assert!(
        !restored.face.playing
            && restored.face.time() == paused.face.time()
            && restored.note == paused.note
    );
    // The route changed before the turn could be sent.
    assert!(restored.face.volume == "-32.0" && restored.face.notice.is_empty());

    room.press(Key::Scene3, 1400);
    room.tick(2150);
    let ready = room.snapshot(2150);
    assert!(ready.face.controls.playback && ready.face.playing && ready.face.time() == "-43:00");
    assert!(
        ready.face.notice == "Setting Compression" && probe(&ready.face).at(233, 233) == Key::Play
    );
    room.tick(2275);
    room.tick(2400);
    room.describe(7400);
    let stale = room.snapshot(7400);
    assert!(
        stale.face.volume == "--" && stale.face.time().is_empty() && stale.face.detail.is_empty()
    );
    assert!(stale.face.warning && stale.face.notice == "Reading expired");
    assert!(!stale.face.controls.playback && !stale.face.controls.volume);
    let stale_taps = probe(&stale.face);
    assert!(stale_taps.at(233, 410) == Key::Scenes && stale_taps.at(233, 55) == Key::None);
    rig.capture(&stale, "source-stale");
    assert!(rig.tap(710, 420) == Tap::None && rig.key(CX, CY - 178) == Key::None);

    room.apply_test(Fault::Offline, 7501);
    let partial = room.snapshot(7501);
    assert!(partial.face.notice == "Plug B unavailable" && partial.face.warning);
    assert!(partial.face.controls.volume && probe(&partial.face).at(233, 233) == Key::Play);
    assert!(partial.status == "Playing" && partial.face.source == "Roku");
    assert!(partial.face.time() == "-42:55");
    rig.capture(&partial, "plug-missing");

    let mut seek = first.clone();
    seek.face.show_playback(
        Playback {
            position: 2730000,
            duration: 5460000,
            sampled_at: 1200,
            playing: true,
        },
        1200,
    );
    assert!(seek.face.time() == "-45:30" && seek.face.percentage() == Some(50));
    rig.capture(&seek, "seek");
    let mut playlist = demo(&starting_at(cfg, cfg.scene_index("phone").unwrap()));
    playlist.tick(125);
    playlist.press(Key::Next, 150);
    let next = playlist.snapshot(150);
    assert!(
        next.face.detail == "Blue Hour"
            && next.face.time() == "-3:56"
            && next.note == "Up next   Old Town"
    );
    rig.capture(&next, "next-track");

    let mut live = first;
    live.face.show_playback(
        Playback {
            position: 0,
            duration: 0,
            sampled_at: 100,
            playing: true,
        },
        5000,
    );
    live.face.detail = "Live stream".into();
    assert!(live.face.time().is_empty() && live.face.progress.is_none());
    rig.capture(&live, "live-stream");
    live.face.notice = "Plug B unavailable".into();
    live.face.warning = true;
    rig.capture(&live, "live-warning");
    let mut changed = cfg.as_ref().clone();
    changed.targets[cfg.initial].input.clear();
    assert!(!demo(&Arc::new(changed.clone())).face.controls.playback);
    changed.targets[cfg.initial].playback = Scene::Off;
    let none = demo(&Arc::new(changed)).snapshot(0);
    assert!(
        none.status == "No player" && !none.face.controls.playback && none.face.controls.volume
    );
}
fn text_fit() {
    let mut fit = Fitter::default();
    assert_eq!(
        fit.fit(&Metrics, "23\u{b0}\n\u{6771}\u{4eac}\u{20000}", 200, 16, 0)
            .to_str()
            .unwrap(),
        "23\u{b0} ???"
    );
    let play = "\u{f04b}";
    assert_eq!(fit.fit(&Metrics, play, 40, 16, 0).to_str().unwrap(), play);
    let line = fit.fit(
        &Metrics,
        "23\u{b0} A long label with extra words",
        100,
        16,
        0,
    );
    assert!(line.to_str().unwrap().starts_with("23\u{b0}") && line.to_bytes().ends_with(b"..."));
    assert!(Metrics.width(16, 0, line) <= 100);
}
pub fn check(rig: &mut Rig<'_>, cfg: &Arc<Config>, example: &Json) {
    page_changes(rig, cfg);
    mode_controls(rig, example);
    switch_preview(rig);
    navigation(rig, cfg);
    display_preferences(rig, example.clone());
    tiles(rig);
    custom(rig, example.clone());
    confirmed_display(rig, cfg);
    text_fit();
}

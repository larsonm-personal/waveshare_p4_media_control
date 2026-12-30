//! The same public wheel operates the raw panel and named input paths.
use avr_control::Compression;
use puck_policy::model::{DisplaySave, Key, Restore, Scene, Screen, View};
use puck_product::config::roles::Phase::{AfterRoute, Before};
use puck_product::{
    config::{Button, Config, Equipment as Action, files::factory},
    desktop::settings,
    display::PageProbe,
    prelude::*,
    room::{Device, Log, Phase, Power},
    sim::{
        Dial, Equipment, Fault, Options, TvLink, switch_trial,
        switches::{Draft, Saved, monitor_line},
    },
};
use std::{cell::Cell, fs, path::Path, rc::Rc, sync::Arc};
fn cfg() -> Config {
    (*factory().model).clone()
}
fn example(name: &str) -> Json {
    settings::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(name),
    )
    .unwrap()
}
fn count(log: &Log, text: &str) -> usize {
    log.lines
        .iter()
        .filter(|(_, line)| line.contains(text))
        .count()
}
fn fixed(cfg: Config) -> Dial {
    Dial::create(
        Arc::new(cfg),
        0,
        Options {
            fixed: true,
            restore: Some(Box::new(|| Some(factory().model.clone().into()))),
            ..Default::default()
        },
        None,
    )
}
#[test]
fn home_reuse_agrees_with_a_fresh_view_across_scene_changes_and_missing_reports() {
    use puck_policy::model::Face;
    use puck_product::sim::Home;
    let mut dial = fixed(cfg());
    let mut face = Face::default();
    let mut home = Home::default();
    let mut saw_player = false;
    let mut saw_warning = false;
    for tick in 0..240 {
        let now = tick * Dial::TICK_MS;
        match tick {
            12 => dial.select(1, now),
            27 | 44 => {
                assert!(dial.room_event("n", now));
            }
            60 => dial.select(0, now),
            110 => dial.select(3, now),
            168 => dial.select(2, now),
            _ => {}
        }
        dial.tick(now);
        let mut fresh_face = Face::default();
        let mut fresh = Home::default();
        face.view = if (27..44).contains(&tick) {
            View::Scenes
        } else {
            View::Home
        };
        fresh_face.view = face.view;
        home.show(&mut face, &dial.run, &dial.devices.avr, now);
        fresh.show(&mut fresh_face, &dial.run, &dial.devices.avr, now);
        assert_eq!(home, fresh, "monitor readings at tick {tick}");
        assert_eq!(face, fresh_face, "display at tick {tick}");
        saw_player |= face.controls.playback;
        saw_warning |= face.warning;
    }
    assert!(saw_player && saw_warning);
}

struct Trace {
    d: Dial,
    now: u64,
}
impl Trace {
    fn new(cfg: Config) -> Self {
        Self {
            d: fixed(cfg),
            now: 0,
        }
    }
    fn count(&self, text: &str) -> usize {
        count(&self.d.run.host.log, text)
    }
    fn press(&mut self, k: Key) {
        self.now += 1;
        self.d.press(k, self.now);
    }
    #[track_caller]
    fn tap(&mut self, expected: Key, x: i32, y: i32) {
        let k = PageProbe::new(&self.d.face).unwrap().at(x, y);
        if !(expected == Key::Play && !self.d.face.controls.playback && k == Key::None) {
            assert_eq!(
                k, expected,
                "({x},{y}) in {:?} {}",
                self.d.face.view, self.d.face.menu.title
            );
        }
        self.press(k);
    }
    fn tick(&mut self) {
        self.now += 125;
        self.d.tick(self.now);
    }
    fn event(&mut self, text: &str) {
        self.now += 1;
        if text == "b" {
            self.d.power.screen = Screen::Dark;
        } else {
            assert!(self.d.room_event(text, self.now));
        }
        self.d.tick(self.now);
    }
    fn turn(&mut self, steps: i32) {
        self.now += 1;
        self.d.turn(steps, self.now);
    }
    fn settle(&mut self) {
        for _ in 0..120 {
            if !self.d.pending(self.now) {
                break;
            }
            self.tick();
        }
        assert!(!self.d.pending(self.now));
        assert_eq!(self.d.run.host.status().phase, Phase::Ready);
    }
    fn shutdown(&mut self) {
        self.tap(Key::Scenes, 233, 411);
        self.tap(Key::Off, 233, 233);
        self.tick();
        let cmd = self.d.run.host.status().command;
        assert_eq!((cmd.device, cmd.slot), (Device::Outlet, 1));
    }
}
#[test]
fn room_inputs_and_interrupts() {
    let mut a = Trace::new(cfg());
    assert!(
        a.d.run.host.log.lines.is_empty() && a.d.face.playing && !a.d.face.scene_tiles[1].selected
    );
    a.press(Key::PlayerKeypad);
    assert!(a.d.face.view == View::Keypad);
    a.turn(1); // Lose the connection before the volume batch can go out.
    a.event("n");
    assert!(a.d.face.view == View::Home && !a.d.face.controls.navigation);
    assert!(!a.d.pending(a.now) && a.d.face.time.is_empty() && !a.d.face.controls.volume);
    a.tap(Key::Play, 233, 233);
    a.event("i");
    assert!(a.d.run.host.seen.receiver.at(a.now) == Power::Unknown && a.d.face.source == "Unknown");
    a.event("n");
    assert!(a.d.face.source == "CBL/SAT" && a.d.face.time.is_empty());
    assert!(!a.d.face.controls.playback && a.d.face.controls.volume);
    a.settle();
    assert!(a.d.face.active == Scene::Roku);
    a.event("i");
    a.settle();
    assert!(a.d.face.active == Scene::Phone);
    assert!(a.d.face.audio == "Stereo" && a.d.face.detail == "Night Train");
    a.event("i");
    assert!(a.d.face.detail.is_empty() && a.d.face.video.is_empty());
    a.settle();
    assert!(a.d.face.active == Scene::Disc);
    let disc_time = a.d.face.time.clone();
    a.event("n");
    a.event("i");
    a.event("n");
    assert!(a.d.face.time.is_empty() && !a.d.face.controls.playback);
    a.settle();
    assert!(a.d.face.active == Scene::Shield && a.d.face.time != disc_time);
    assert!(0 == a.count("Sent ") && 0 == a.count("Selected ") && 0 == a.count("retry"));
    a.press(Key::PlayerKeypad);
    a.tap(Key::NavRight, 345, 233);
    assert!(
        a.d.face.highlight == Key::NavRight
            && a.count("Sent Right to Shield via Android TV Remote model") == 1
    );
    a.tap(Key::NavBack, 121, 139);
    a.tap(Key::NavHome, 345, 139);
    assert!(
        a.d.face.view == View::Keypad
            && a.count("Sent Back to Shield") == 1
            && a.count("Sent Home to Shield") == 1
    );
    a.tap(Key::Home, 233, 55);
    assert!(a.d.face.view == View::Home && a.count("Sent Home to Shield") == 1);
    a.tap(Key::Play, 233, 233);
    assert!(!a.d.face.playing);
    a.tap(Key::Play, 233, 233);
    assert!(a.d.face.playing && a.count("Sent Play/Pause to Shield") == 2);
    assert!(a.d.face.volume == "-32.0");
    a.turn(3);
    a.turn(-3);
    assert!(!a.d.pending(a.now) && 0 == a.count("Sent Denon volume"));
    a.turn(2);
    a.turn(1);
    a.tick();
    assert!(a.d.face.volume == "-32.0" && a.d.devices.avr.zone.db.unwrap() == -32.);
    assert!(a.count("Sent Denon volume +1.5 dB to -30.5") == 1);
    a.tick();
    assert!(a.d.face.volume == "-30.5" && a.d.devices.avr.zone.db.unwrap() == -30.5);
    a.tap(Key::Mute, 233, 54);
    assert!(!a.d.face.muted);
    a.tick();
    assert!(a.d.face.muted && a.count("Sent Denon mute on") == 1);
    a.tap(Key::Mute, 233, 54);
    a.tick();
    assert!(!a.d.face.muted && a.count("Sent Denon mute off") == 1);

    a.event("b");

    a.event("h");

    assert!(a.d.face.volume == "-30.5");
    a.turn(-1);
    assert!(a.d.face.volume == "--" && a.count("Sent Denon volume") == 1);
    a.tick();
    assert!(a.d.face.volume == "-32.5" && a.count("Sent Denon volume -0.5 dB to -33.0") == 1);
    a.settle();
    assert!(a.d.face.volume == "-33.0");

    a.event("l");
    a.turn(1);
    a.tick();
    a.turn(2);
    a.settle();
    assert!(a.count("Refreshing without retry") == 1 && a.count("Sent Denon volume") == 3);
    assert!(
        a.d.run
            .host
            .log
            .lines
            .back()
            .unwrap()
            .1
            .contains("Denon reported -32.5 dB, mute off")
    );
    assert!(a.d.face.volume == "-32.5" && a.d.devices.avr.zone.db.unwrap() == -32.5);

    // The picker returns to Home to show a volume change. The Settings list
    // consumes turns even at its limit or inside the confirmation dialog.
    a.tap(Key::Scenes, 233, 411);
    a.turn(-1);
    assert!(a.d.face.view == View::Home);
    a.settle();
    assert!(a.d.face.volume == "-33.0");
    a.tap(Key::Scenes, 233, 411);
    a.tap(Key::Settings, 233, 411);
    let before_scroll = a.d.run.host.log.lines.len();
    a.tap(Key::TimeDisplay, 233, 263);
    a.turn(-6);
    assert!(
        a.d.face.list.first == 2
            && !a.d.pending(a.now)
            && a.d.run.host.log.lines.len() == (before_scroll)
    );
    a.tap(Key::AudioInfo, 233, 263);
    a.turn(-12);
    a.tap(Key::Switches, 233, 263);
    a.tap(Key::Row1, 233, 143);
    assert!(a.d.face.menu.title == "Plug A");
    assert!(a.d.face.menu.rows[1].note == "Off first  /  3 s before standby");
    a.tap(Key::Row1, 233, 143); // Link outlet
    assert!(a.d.face.menu.title == "Link outlet" && a.d.face.list.count == 5);
    a.turn(-1);
    a.tap(Key::Row3, 233, 263); // #4
    assert!(a.d.face.menu.rows[1].title == "#4  Side table");
    a.tap(Key::None, 233, 263); // Double tap cannot confirm.
    a.tap(Key::Back, 233, 411);
    assert!(a.d.face.menu.title == "Link outlet" && a.d.face.list.first == 1);
    a.tap(Key::Row1, 233, 143); // #2, same label as #1
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.rows[0].title == "#2  Media rack");
    a.tap(Key::Back, 233, 411);
    assert!(a.d.face.menu.rows[0].note == "sub_a  /  Demo #2");
    a.tap(Key::Row2, 233, 203); // Plug B cannot take A's choice.
    a.tap(Key::Row1, 233, 143);
    assert!(a.d.face.list.count == 4 && a.d.face.menu.rows[1].title == "#3  Reading lamp");
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Row2, 233, 203); // Replace #2 with #1
    assert!(a.d.face.menu.title == "Replace outlet?");
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.rows[0].title == "#1  Media rack");
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Row1, 233, 143);
    assert!(a.d.face.menu.title == "Unlink outlet?");
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.rows[0].title == "Link outlet");
    a.turn(-2);
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.title == "Shield" && a.d.face.menu.rows[1].title == "Audio on");
    assert!(a.d.face.menu.rows[2].note == "At least 3 s before switch on");
    a.tap(Key::Back, 233, 411);
    assert!(a.d.face.list.first == 2);
    a.turn(-10);
    a.tap(Key::Row4, 233, 323);
    assert!(a.d.face.menu.title == "Scene template");
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Back, 233, 411);
    assert!(a.d.face.view == View::Settings && a.d.face.volume == "-33.0");
    assert!(a.d.run.host.log.lines.len() == (before_scroll));
    a.tap(Key::RestoreDefaults, 233, 323);
    a.turn(2);
    assert!(a.d.face.restore == Restore::Confirm && a.d.face.list.first == 4);
    a.tap(Key::CancelDefaults, 233, 411);
    assert!(
        !a.d.face.settings.show_audio
            && a.d.face.settings.elapsed
            && a.d.run.host.log.lines.len() == (before_scroll)
    );
    a.tap(Key::RestoreDefaults, 233, 323);
    a.tap(Key::ConfirmDefaults, 233, 263);
    assert!(
        a.d.face.view == View::Home && a.d.face.settings.show_audio && !a.d.face.settings.elapsed
    );
    assert!(a.d.face.volume == "-33.0" && a.count("Restored factory defaults") == 1);

    a.shutdown();
    a.tap(Key::Scene3, 130, 336);
    assert!(a.d.run.host.status().phase == Phase::Finishing);
    assert!(a.d.face.source == "Media Player" && a.d.face.audio == "Switching to Roku");
    assert!(!a.d.face.controls.playback);
    a.settle();
    assert!(a.d.face.active == Scene::Roku);

    a.shutdown();
    a.tick();
    assert!(a.d.run.host.status().phase == Phase::Lead);
    // Change course on the last tick before the receiver would turn off.
    let delay = a.d.run.host.status().remaining;
    for _ in (125..delay).step_by(125) {
        a.tick();
    }
    assert!(a.d.run.host.status().phase == Phase::Lead && a.d.run.host.status().remaining <= 125);
    a.tap(Key::Scene2, 336, 130);
    a.settle();
    assert!(a.d.face.active == Scene::Shield);
    assert!(a.d.face.preset == "Shield");
    a.event("i");
    assert!(a.d.face.preset.is_empty());
    a.settle();
    a.event("i");
    a.settle();
    a.tap(Key::Play, 233, 233);
    a.tap(Key::Next, 411, 233);
    assert!(!a.d.face.playing && a.d.face.detail == "Blue Hour");
    assert!(a.d.snapshot(a.now).note == "Up next   Old Town");
    a.event("n");
    assert!(a.d.face.audio == "Disconnected" && a.d.face.detail.is_empty());
    a.event("n");
    assert!(!a.d.face.playing && a.d.face.detail == "Blue Hour");
    assert!(0 == a.count("Sent Denon off"));

    a.shutdown();
    a.settle();
    assert!(a.count("Sent Denon off") == 1);
    assert!(a.d.run.host.seen.receiver.at(a.now) == Power::Off);
    assert!(a.d.face.source == "Room" && a.d.face.audio == "Room off");
    assert!(a.d.face.detail.is_empty() && a.d.face.time.is_empty() && !a.d.face.warning);
    let after_shutdown = a.d.run.host.log.lines.len();
    a.turn(1);
    assert!(
        a.d.face.view == View::Scenes
            && !a.d.pending(a.now)
            && a.d.run.host.log.lines.len() == (after_shutdown)
    );
    a.event("n");
    a.tap(Key::Home, 233, 54);
    assert!(a.d.face.view == View::Home && a.d.face.source == "Unknown");
    a.event("n");
    assert!(a.d.face.view == View::Scenes && !a.d.face.can_turn_off);

    // A quiet Shield preset can be tried even with all four tiles occupied.
    // Neither scrolling, changing source nor returning to the draft runs it.
    let before_draft = a.d.run.host.log.lines.len();
    a.tap(Key::Settings, 233, 411);
    a.turn(-12);
    a.tap(Key::Switches, 233, 263);
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.title == "Choose source");
    a.tap(Key::Row2, 233, 203);
    assert!(a.d.face.menu.rows[0].note == "Shield" && a.d.face.menu.rows[2].note == "Audio on");
    a.tap(Key::Row3, 233, 263);
    assert!(!a.d.face.menu.rows[0].opens && a.d.face.menu.rows[1].opens);
    a.tap(Key::Row2, 233, 203); // Remove Audio on.
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Row2, 233, 203);
    a.tap(Key::None, 233, 203); // Audio on is never valid in Before.
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Back, 233, 411);
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Row1, 233, 143);
    assert!(
        a.d.face.menu.rows[0].note == "Blu-ray"
            && a.d.face.menu.rows[1].note == "Audio off"
            && a.d.face.menu.rows[2].note == "None"
    );
    a.tap(Key::Row1, 233, 143);
    a.tap(Key::Row2, 233, 203);
    a.tap(Key::Back, 233, 411);
    assert!(a.d.face.menu.rows[2].title == "Resume draft");
    a.tap(Key::Row3, 233, 263);
    assert!(a.d.face.menu.rows[1].note == "Audio off" && a.d.face.menu.rows[2].note == "None");
    a.tap(Key::Row4, 233, 323);
    assert!(
        a.d.face.menu.rows[1].title == "Plug A  /  Unlinked"
            && a.d.face.menu.rows[2].note == "Before  /  Off  /  Required"
    );
    assert!(a.d.run.host.log.lines.len() == (before_draft));
    a.tap(Key::Row1, 233, 143);
    a.settle();
    assert!(a.count("Selected Shield draft") == 1 && a.count("Shield draft ready") == 1);
    assert!(a.d.face.active == Scene::Shield && !a.d.face.scene_tiles[1].selected);
    assert!(a.d.face.source == "Shield" && a.d.face.preset == "Shield draft");
    assert!(
        a.d.run
            .host
            .seen
            .switches
            .iter()
            .all(|o| o.at(a.now) == Power::Off)
    );
    a.tap(Key::Scenes, 233, 411);
    a.tap(Key::Scene2, 336, 130); // Original Shield still requests both plugs on.
    assert!(a.d.face.preset.is_empty());
    a.settle();
    assert!(a.d.face.scene_tiles[1].selected && a.d.face.preset == "Shield");
    assert!(
        a.d.run
            .host
            .seen
            .switches
            .iter()
            .all(|o| o.at(a.now) == Power::On)
    );

    // A fault on the running room follows the real worker clock. No
    // fast-forward or extra scene selection comes from the monitor.
    let stopped = a.count("Stopped. Plug B timed out");
    let standby = a.count("Sent Denon off");
    let plug_b = a.count("Sent Plug B off");
    a.event("s 1 stuck");

    a.shutdown();
    for _ in 0..110 {
        if !a.d.pending(a.now) {
            break;
        }
        a.tick();
    }
    assert!(!a.d.pending(a.now) && a.d.run.host.status().phase == Phase::Failed);
    assert!(
        a.count("Sent Plug B off") == plug_b + 3
            && a.count("Stopped. Plug B timed out") == stopped + 1
    );
    a.event("s 1 normal");

    a.tick();
    assert!(a.count("Sent Denon off") == standby && a.count("Sent Plug B off") == plug_b + 3);
    assert!(a.d.face.can_retry_off);
    a.tap(Key::RetryOff, 233, 233);
    assert!(!a.d.face.can_retry_off);
    a.settle();
    assert!(a.count("Sent Denon off") == standby + 1 && a.count("Sent Plug B off") == plug_b + 4);
}

#[test]
fn infrared_hides_frame() {
    let mut a = Trace::new(settings::parse(&example("ir-buttons.example.json")).unwrap());
    assert_eq!(a.d.face.pages.home.labels[0], "AVR info");
    a.tap(Key::IrTop, 233, 55);
    assert_eq!(a.d.face.notice, "IR preview  /  AVR info");
    assert_eq!(a.d.phase(a.now), "preview");
    assert_eq!(a.count("Denon/DNK-04-01  /  INFO / OSD"), 1);
    let redraws = (0..28)
        .filter(|_| {
            a.now += 125;
            a.d.tick(a.now)
        })
        .count();
    assert_eq!(redraws, 1);
    assert_eq!(a.d.phase(a.now), "ready");
    assert!(a.d.face.notice.is_empty());
    a.tap(Key::IrLeft, 55, 233);
    assert_eq!(a.d.face.notice, "IR preview  /  Menu");
    assert_eq!(a.count("Panasonic"), 1);
    a.tap(Key::IrRight, 411, 233);
    assert_eq!(a.d.face.notice, "IR preview  /  Sample");
    assert_eq!(a.count("(right)  Private frame  /  No signal sent"), 1);
    assert_eq!(a.count("Sample"), 0);
    a.tap(Key::Scenes, 233, 411);
    a.tap(Key::Home, 233, 411);
    assert!(a.d.face.notice.is_empty());
}

#[test]
fn running_clock() {
    let start = 72000;
    let mut d = Dial::new(factory().model.clone(), start);
    assert_eq!(d.face.time, "-56:53");
    assert!(!d.tick(start + 125));
    assert!(d.tick(start + 500));
    assert_eq!(d.face.time, "-56:52");
    assert!(d.tick(start + 7500));
    assert_eq!(d.face.time, "-56:45");
    assert!(d.run.host.log.lines.is_empty());
    d.press(Key::Play, start + 7500);
    assert!(!d.tick(start + 17500) && !d.face.playing && d.face.time == "-56:45");
    assert_eq!(d.run.host.log.lines[0].0, 79500);
    d.press(Key::Play, start + 17500);
    assert!(d.tick(start + 20000) && d.face.playing && d.face.time == "-56:43");
    d.tick(start + 77499);
    assert_eq!(d.face.screen, Screen::Awake);
    assert!(d.tick(start + 77500) && d.face.screen == Screen::Dark);
    assert!(!d.tick(start + 78500));
    d.press(Key::Play, start + 78500);
    assert!(
        !d.tick(start + 78501)
            && d.face.screen == Screen::Awake
            && d.face.playing
            && d.run.host.log.lines.len() == 2
    );
    assert!(d.tick(start + 138500) && d.face.screen == Screen::Dark);
    d.room_event("h", start + 138501);
    assert!(!d.tick(start + 138501) && d.face.volume == "-32.0");
    assert!(d.turn(-1, start + 138502) && d.face.volume == "--");
    assert_eq!(
        count(&d.run.host.log, "Checking Denon volume after wake"),
        1
    );
    assert!(d.tick(start + 138627) && d.face.volume == "-34.0");
    assert_eq!(
        count(&d.run.host.log, "Sent Denon volume -0.5 dB to -34.5"),
        1
    );
    assert!(d.tick(start + 138752) && d.face.volume == "-34.5");
    let n = d.run.host.log.lines.len();
    d.tick(start + 148752);
    assert!(d.run.host.log.lines.len() == n && d.face.volume == "-34.5");
    d.press(Key::Scenes, start + 148753);
    assert!(!d.tick(start + 150753) && d.face.view == View::Scenes);
}

#[test]
fn scene_feedback() {
    let mut c = cfg();
    c.pages.by_scene.entry("shield".into()).or_default().center = Some(Key::PauseOnly);
    c.pages
        .by_scene
        .entry("roku".into())
        .or_default()
        .ring
        .insert(1, Button::Key(Key::None));
    let mut a = Trace::new(c);
    assert_eq!(a.d.face.home_scene.as_deref(), Some("shield"));
    assert_eq!(a.d.face.pages.home.center, Key::PauseOnly);
    assert_eq!(
        a.d.readings(0),
        "Media Player\tOn\tShield\tAuto  /  Compression Off  /  Dynamic Vol Off\tOn\tOn"
    );
    a.event("n");
    assert_eq!(a.d.face.home_scene.as_deref(), Some(""));
    assert_eq!(a.d.face.pages.home.center, Key::Play);
    assert_eq!(
        a.d.readings(1),
        "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown"
    );
    a.event("i");
    assert_eq!(
        a.d.readings(2),
        "Unknown\tUnknown\tUnknown\t\tUnknown\tUnknown"
    );
    a.event("n");
    assert!(a.d.readings(3).starts_with("CBL/SAT\tOn\tWaiting\t"));
    a.tick();
    assert_eq!(a.d.face.home_scene.as_deref(), Some("roku"));
    assert_eq!(a.d.face.pages.home.ring[1], Key::None);
    assert!(a.d.readings(128).starts_with("CBL/SAT\tOn\tRoku\t"));
    a.event("s 1 lost");
    assert!(a.d.readings(129).ends_with("\tOn\tUnknown"));
    a.event("s 1 normal");
    a.event("s 1 stale");
    a.d.tick(5130);
    assert!(a.d.readings(5130).ends_with("\tOn\tStale"));
    a.d.press(Key::Scenes, 5140);
    a.d.press(Key::Scene2, 5141);
    a.d.tick(5142);
    assert_eq!(a.d.face.home_scene.as_deref(), Some(""));
    assert_eq!(a.d.face.pages.home.ring[1], Key::Next);
    let mut guard = fixed(cfg());
    guard.press(Key::Off, 1);
    guard.tick(126);
    guard.tick(251);
    assert_eq!(guard.run.host.status().phase, Phase::Lead);
    let at = 251 + guard.run.host.status().remaining;
    assert!(guard.room_event("s 1 stale", 252));
    guard.tick(at);
    assert_eq!(guard.run.host.seen.outlet(1).at(at), Power::Off);
    assert!(guard.readings(at).ends_with("\tOff\tStale"));
    let mut c = cfg();
    c.targets[c.initial].input = "Private route".into();
    let custom = fixed(c);
    assert_eq!(custom.home.input, "Private route");
    assert!(custom.readings(0).starts_with("custom input\tOn\tShield\t"));
}

#[test]
fn tv_link_during_reconnect() {
    let mut d = fixed(cfg());
    assert!(d.room_event("cec standby", 0));
    d.press(Key::Scene4, 1);
    for now in (126..=3251).step_by(125) {
        d.tick(now);
    }
    assert_eq!(d.devices.pending().unwrap().device, Device::Tv);
    assert!(d.room_event("n", 3252));
    assert!(d.room_event("n", 3253));
    assert!(!d.run.host.pending());
    d.room_event("cec independent", 3254);
    assert_eq!(d.devices.link, TvLink::Standby);
    d.tick(3376);
    assert!(d.run.host.room_off(3376));
    d.room_event("cec independent", 3377);
    assert_eq!(d.devices.link, TvLink::Independent);
    d.press(Key::Scene2, 3378);
    assert_eq!(d.devices.pending().unwrap().device, Device::Receiver);
}

#[test]
fn compression_goals() {
    use Key::*;
    let mut c = cfg();
    for (slot, command, label) in [
        (0, Action::Choose, ""),
        (1, Action::Compression(Compression::Medium), ""),
        (3, Action::Compression(Compression::Off), "Movie"),
    ] {
        c.pages.bind(
            slot,
            Button::Device {
                label: label.into(),
                command,
            },
        );
    }
    let mut d = fixed(c);
    let before = d.devices.snapshot(&d.cfg);
    d.devices.service = false;
    let rows = d.face.list.count;
    d.press(EquipmentTop, 1);
    assert_eq!(d.face.view, View::Choices);
    assert_eq!(d.face.choices.title, "Compression");
    assert_eq!(
        d.face.choices.rows[d.face.choices.current as usize].title,
        "Off"
    );
    d.turn(-3, 2);
    assert_eq!(d.face.list.position(), 60);
    assert!(!d.volume.pending());
    d.press(Back, 3);
    assert_eq!((d.face.view, d.face.list.count), (View::Home, rows));
    assert!(d.run.host.log.lines.is_empty() && !d.run.goals.compression.pending());
    d.press(EquipmentTop, 4);
    d.press(Row3, 5);
    assert!(d.face.view == View::Home && d.run.goals.compression.pending());
    d.press(EquipmentRight, 6);
    d.tick(130);
    let after = d.devices.snapshot(&d.cfg);
    assert_eq!(after.compression, Compression::Medium);
    assert!(
        !d.face.warning
            && d.face.notice.contains("confirmed")
            && d.home.audio.contains("Compression Medium")
    );
    assert_eq!(
        (
            before.on,
            before.input,
            before.sound,
            before.db,
            before.muted,
            before.loudness,
            before.dynamic_volume,
            before.dynamic_eq,
            before.tv_on,
            before.outlets
        ),
        (
            after.on,
            after.input,
            after.sound,
            after.db,
            after.muted,
            after.loudness,
            after.dynamic_volume,
            after.dynamic_eq,
            after.tv_on,
            after.outlets
        )
    );
    assert!(!d.run.goals.compression.pending());
    d.press(EquipmentRight, 130);
    assert_eq!(count(&d.run.host.log, "Sent Denon compression Medium"), 1);
    assert!(
        d.run
            .host
            .log
            .lines
            .back()
            .unwrap()
            .1
            .contains("already set")
    );
    d.press(EquipmentLeft, 130);
    d.press(EquipmentRight, 131);
    d.tick(255);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    d.tick(380);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Medium);
    d.devices.service = true;
    d.press(Scenes, 401);
    d.press(Scene2, 402);
    for now in (527..6000).step_by(125) {
        if !d.run.host.pending() {
            break;
        }
        d.tick(now);
    }
    assert!(!d.run.host.pending() && d.run.host.status().phase == Phase::Ready);
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    assert_eq!(d.run.host.target.id, "shield");
    d.tick(5999);
    d.press(EquipmentRight, 6000);
    assert!(d.run.goals.compression.pending());
    d.room_event("i", 6010);
    d.tick(6250);
    assert!(!d.run.goals.compression.pending());
    assert_eq!(d.devices.snapshot(&d.cfg).compression, Compression::Off);
    assert_eq!(
        count(&d.run.host.log, "Denon compression Medium cancelled"),
        1
    );
}

#[test]
fn save_display() {
    use Key::*;
    let record = Rc::new(Cell::new(Option::None));
    let writable = Rc::new(Cell::new(false));
    let mount = || {
        let (file, can) = (record.clone(), writable.clone());
        let (prior, allow) = (record.clone(), writable.clone());
        let mut c = cfg();
        if let Some(settings) = record.get() {
            c.policy = settings;
        }
        Dial::create(
            Arc::new(c),
            0,
            Options {
                display: Some(Box::new(move |s| {
                    if can.get() {
                        file.set(Some(*s));
                    }
                    can.get()
                })),
                restore: Some(Box::new(move || {
                    if !allow.get() {
                        return Option::None;
                    }
                    prior.set(Option::None);
                    Some(factory().model.clone().into())
                })),
                ..Options::default()
            },
            Option::None,
        )
    };
    let mut d = mount();
    d.press(Settings, 100);
    d.press(TimeDisplay, 200);
    assert!(record.get().is_none() && d.run.host.log.lines.is_empty());
    d.press(SaveDisplay, 300);
    assert!(record.get().is_none() && d.face.display_save == DisplaySave::Failed);
    writable.set(true);
    d.press(SaveDisplay, 400);
    d.press(SaveDisplay, 500);
    assert!(
        record.get().unwrap().elapsed
            && d.run.host.log.lines.len() == 2
            && d.face.display_save == DisplaySave::Saved
    );
    d.press(TimeDisplay, 600);
    assert!(record.get().unwrap().elapsed && d.face.display_save == DisplaySave::Ready);
    let mut d = mount();
    assert!(d.face.settings.elapsed);
    d.press(Settings, 100);
    d.press(RestoreDefaults, 200);
    d.press(CancelDefaults, 300);
    assert!(record.get().is_some());
    writable.set(false);
    d.press(RestoreDefaults, 400);
    d.press(ConfirmDefaults, 500);
    assert!(d.face.restore == Restore::Failed && d.face.settings.elapsed && record.get().is_some());
    writable.set(true);
    d.press(RestoreDefaults, 600);
    d.press(ConfirmDefaults, 700);
    assert!(record.get().is_none() && !d.face.settings.elapsed && !d.run.host.pending());
}

fn export(d: &Draft, c: &Config) -> Json {
    let scene = d.json(c).unwrap();
    let line = monitor_line(&scene);
    assert!(line.is_ascii());
    assert_eq!(serde_json::from_str::<Json>(&line).unwrap(), scene);
    scene
}

#[test]
fn draft_serialization_preserves_escaped_text_and_non_bmp_characters() {
    let item = json!({"label":"\u{1f3b5} \"Caf\u{e9}\"", "input":"\\u2139\nUSB", "after_route":[]});
    let line = monitor_line(&item);
    assert!(line.is_ascii() && !line.contains('\n'));
    assert!(line.contains("\\ud83c\\udfb5"));
    assert_eq!(serde_json::from_str::<Json>(&line).unwrap(), item);
}

#[test]
fn overlapping_groups() {
    let mut doc = (*factory().wheel).clone();
    doc["subscenes"]["extra"] =
        json!({"label":"Extra delay","set":{"sub_b":"on"},"required":false,"receiver_on_ms":5000});
    doc["subscenes"]["shortcut"] = json!({"label":"Shortcut","set":{"sub_b":"on"}});
    doc["new_scene_defaults"]["after_route"] = json!(["extra", "audio_on", "extra"]);
    doc["scenes"][1]["label"] = "OUTPUT \"Caf\u{e9}\"".into();
    doc["scenes"][1]["input"] = "Denon \\ \"Aux\"".into();
    doc["scenes"][2] =
        json!({"id":"draft","label":"No receiver","receiver":"leave","tv":"on","playback":"none"});
    let c = Config::parse(&doc).unwrap();
    assert!(Draft::new(&c, 0).is_none());
    assert!(Draft::new(&c, 3).is_none());
    let mut draft = Draft::new(&c, 2).unwrap();
    assert_eq!(draft.id, "draft_2");
    assert_eq!(draft.groups(AfterRoute).len(), 2);
    assert_eq!(c.plan.groups[draft.groups(AfterRoute)[0]].id, "extra");
    assert!(c.draft_source(0).is_none() && c.draft_source(3).is_none());
    let s = export(&draft, &c);
    assert_eq!(s["id"], "draft_2");
    assert_eq!(s["label"], draft.label);
    assert_eq!(s["input"], doc["scenes"][1]["input"]);
    assert_eq!(s["after_route"], json!(["extra", "audio_on"]));
    let tasks = draft.target(&c).unwrap().switches.after_route;
    assert!(
        tasks.len() == 2
            && tasks[0].slot == 1
            && tasks[0].required
            && tasks[0].receiver_on_ms == 5000
    );
    assert!(!draft.toggle(&c, AfterRoute, 0) && !draft.toggle(&c, Before, 3));
    assert!(draft.toggle(&c, AfterRoute, draft.groups(AfterRoute)[0]));
    let tasks = draft.target(&c).unwrap().switches.after_route;
    assert!(tasks.len() == 2 && tasks[1].receiver_on_ms == 3000);
    assert!(draft.toggle(&c, AfterRoute, draft.groups(AfterRoute)[0]));
    assert!(draft.choose(&c, 1) && draft.target(&c).unwrap().switches.after_route.is_empty());
    assert_eq!(c.targets[1].switches.after_route.len(), 2);
    let changed = export(&draft, &c);
    assert_eq!(changed["label"], draft.label);
    assert_eq!(changed["input"], "Blu-ray");
    assert_eq!(changed["before"], json!([]));
    assert_eq!(changed["after_route"], json!([]));
}
#[test]
fn draft_to_disk() {
    use Key::*;
    let folder = std::env::temp_dir().join(format!(
        "puck-draft-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&folder).unwrap();
    let local = folder.join(settings::LOCAL);
    let previous = folder.join(settings::PREVIOUS);
    let file = folder.join("scene-draft.local.json");
    let temp = folder.join("scene-draft.local.json.tmp");
    let mut doc = (*factory().wheel).clone();
    doc["home_assistant"]["switches"]["sub_a"]["entity_id"] = "switch.private_outlet".into();
    settings::write(&folder, &doc, Some((*factory().wheel).clone())).unwrap();
    let dir = folder.clone();
    let mut a = Trace {
        now: 0,
        d: Dial::create(
            Arc::new(settings::parse(&doc).unwrap()),
            0,
            Options {
                save_draft: Some(Box::new(move |scene| {
                    if settings::save_draft(&dir, scene).is_ok() {
                        Saved::Saved
                    } else {
                        Saved::Failed
                    }
                })),
                ..Default::default()
            },
            Option::None,
        ),
    };
    for k in [Settings, Switches, Row3, Row2, Row4] {
        a.press(k);
    }
    assert_eq!(a.d.face.menu.rows[2].title, "Plug A  /  Link saved");
    assert_eq!(a.d.face.menu.rows[3].title, "Plug B  /  Unlinked");
    assert!(!file.exists());
    a.press(Row2);
    let saved = settings::read(&file).unwrap();
    assert_eq!(saved["id"], "draft");
    assert_eq!(saved["after_route"], json!(["audio_on"]));
    assert_eq!(saved["audio"], doc["scenes"][1]["audio"]);
    assert!(!saved.to_string().contains("private_outlet"));
    for k in [Back, Row3, Row2, Back, Row2, Row1, Back, Row4] {
        a.press(k);
    }
    fs::create_dir(&temp).unwrap();
    a.press(Row2);
    assert_eq!(a.d.face.menu.rows[1].title, "Save failed. Retry");
    assert_eq!(settings::read(&file).unwrap(), saved);
    fs::remove_dir(&temp).unwrap();
    a.press(Row2);
    let quiet = settings::read(&file).unwrap();
    assert_eq!(a.d.face.menu.rows[1].title, "Draft saved");
    assert_eq!(quiet["before"], json!(["audio_off"]));
    assert_eq!(quiet["after_route"], json!([]));
    assert_eq!(settings::read(&local).unwrap(), doc);
    assert_eq!(
        &settings::read(&previous).unwrap(),
        factory().wheel.as_ref()
    );
    let c = cfg();
    let mut draft = Draft::new(&c, 2).unwrap();
    assert_eq!(export(&draft, &c), saved);
    assert!(draft.toggle(&c, AfterRoute, 1) && draft.toggle(&c, Before, 0));
    assert_eq!(export(&draft, &c), quiet);
    a.turn(-1);
    a.press(Row4);
    a.press(Back);
    assert_eq!(a.d.face.menu.title, "Review draft");
    assert_eq!(a.d.face.list.first, 1);
    a.press(Row4);
    a.press(Row2);
    assert_eq!(a.d.face.menu.rows[2].title, "New scene");
    assert_eq!(settings::read(&file).unwrap(), quiet);
    a.press(Row3);
    a.press(Row2);
    assert_eq!(a.d.face.menu.rows[2].note, "Audio on");
    doc["scenes"][3] = quiet;
    doc["new_scene_defaults"]["after_route"] = json!([]);
    let c = Config::parse(&doc).unwrap();
    assert_eq!(c.targets[4].switches.before.len(), 2);
    assert!(c.targets[4].switches.after_route.is_empty());
    doc["scenes"][3] = saved;
    doc["subscenes"]["audio_on"]["receiver_on_ms"] = 4500.into();
    let c = Config::parse(&doc).unwrap();
    for t in &c.targets[1..] {
        assert_eq!(t.switches.after_route[0].receiver_on_ms, 4500);
    }
    for p in [local, previous, file] {
        fs::remove_file(p).unwrap();
    }
    fs::remove_dir(&folder).unwrap();
}

#[test]
fn retry_accounting() {
    let mut c = cfg();
    c.timeout = 500;
    c.max_attempts = 3;
    let mut d = fixed(c.clone());
    d.turn(1, 5);
    d.press(Key::Play, 10);
    d.press(Key::Settings, 15);
    d.turn(2, 20);
    d.tick(79);
    assert_eq!(d.run.host.log.lines.len(), 1);
    assert_eq!(count(&d.run.host.log, "Sent Play/Pause to Shield"), 1);
    d.tick(80);
    assert_eq!(d.run.host.log.lines.len(), 2);
    assert_eq!(
        d.run.host.log.lines[1],
        (
            80,
            "Sent Denon volume +0.5 dB to -31.5 dB via room model".to_string()
        )
    );
    d.devices.set_fault(Fault::Stuck, 1);
    d.press(Key::Off, 125);
    for t in (250..=2500).step_by(125) {
        d.tick(t);
    }
    let log = &d.run.host.log;
    for (s, n) in [
        ("Sent Plug B off", 3),
        ("500 ms timeout, 2 retries", 2),
        ("Stopped. Plug B timed out on attempt 3/3", 1),
        ("Sent Denon off", 0),
    ] {
        assert_eq!(count(log, s), n, "{s} {log:?}");
    }
    for (t, s) in [
        (750, "Write retry 1/2  Sent Plug B off"),
        (1250, "Write retry 2/2  Sent Plug B off"),
    ] {
        assert!(
            log.lines
                .iter()
                .any(|(at, text)| *at == t && text.contains(s))
        );
    }
    d.devices.set_fault(Fault::Normal, 1);
    d.run.retry(2625);
    for t in (2750..=6750).step_by(125) {
        d.tick(t);
    }
    for (s, n) in [
        ("Manual retry of Off", 1),
        ("Sent Plug B off", 4),
        ("Sent Denon off", 1),
        ("Off ready", 1),
    ] {
        assert_eq!(count(&d.run.host.log, s), n, "{s}");
    }
    c.max_attempts = 2;
    let mut d = fixed(c.clone());
    d.devices.set_fault(Fault::Offline, 1);
    d.press(Key::Off, 125);
    for t in (250..=2000).step_by(125) {
        d.tick(t);
    }
    for (s, n) in [
        ("Waiting for Plug B reading", 2),
        ("Read retry 1/1  Waiting for Plug B reading", 1),
        ("Sent Plug B", 0),
        ("Stopped.", 1),
    ] {
        assert_eq!(count(&d.run.host.log, s), n, "{s}");
    }
    let mut d = Dial::create(
        Arc::new(c),
        0,
        Options {
            link: TvLink::Standby,
            ..Default::default()
        },
        None,
    );
    d.select(d.cfg.scene_index("phone").unwrap(), 125);
    for t in [125, 250, 375] {
        d.tick(t);
    }
    assert_eq!(d.run.host.status().phase, Phase::Lead);
    d.apply_test(Fault::Stale, 500);
    d.tick(3375);
    assert_eq!(d.run.host.seen.outlet(1).at(3375), Power::Off);
    assert_eq!(d.home.note, "Audio off  /  1/2  /  Stale reading");
    for t in (3500..=5000).step_by(125) {
        d.tick(t);
    }
    for (s, n) in [
        ("(stale, no write)", 2),
        ("Read retry 1/1", 1),
        ("Linked TV standby blocked", 1),
        ("Sent TV off", 0),
        ("Sent Plug B off", 1),
        ("Sent Denon off", 0),
    ] {
        assert_eq!(count(&d.run.host.log, s), n, "{s}");
    }
}
#[test]
fn private_switch_diagnostics() {
    let mut c = Config::parse(&example("docs/examples/switch-scenes.proposal.json")).unwrap();
    c.initial = c.scene_index("shield").unwrap();
    for role in &mut c.plan.roles.switches {
        role.id = format!("private-{}", role.id);
    }
    let c = Arc::new(c);
    let original = Equipment::new(&c, TvLink::Independent, true, None);
    for (slot, role) in c.switches().iter().enumerate() {
        let lamp = role.id == "private-lamp";
        for (mode, sends, waits, writes, reads) in [
            (Fault::Normal, 1, 0, 0, 0),
            (Fault::Slow, 1, 0, 0, 0),
            (Fault::Offline, 0, 3, 0, 2),
            (Fault::Stale, 1, 2, 0, 2),
            (Fault::Stuck, 3, 0, 2, 0),
        ] {
            let mut log = Log::default();
            switch_trial(&c, original.clone(), slot, mode, &mut 0, &mut log);
            let n = |s: &str| count(&log, s);
            let failed = writes + reads == 2;
            assert_eq!(n("Retry test ended"), 1);
            assert_eq!(n(&format!("Retry test started. {}", role.label)), 1);
            assert!(n(if lamp { "[Lamp off]" } else { "[Audio off]" }) > 0);
            assert_eq!(n("switch.") + n(&role.id), 0);
            for (s, expected) in [
                ("Skipped optional switch", failed && lamp),
                ("Stopped.", failed && !lamp),
                ("Denon standby blocked", failed && !lamp),
                ("Sent Denon off", !lamp && !failed),
                ("Sent TV off", !lamp && !failed),
                ("retry 1/2", failed),
                ("retry 2/2", failed),
            ] {
                assert_eq!(n(s), usize::from(expected), "{s} {log:?}");
            }
            assert_eq!(n(" ready") + n("Stopped."), 1);
            assert_eq!(n(&format!("Sent {} off", role.label)), sends);
            assert_eq!(n(&format!("Waiting for {} reading", role.label)), waits);
            assert_eq!(
                n("(stale, no write)"),
                if mode == Fault::Stale { waits } else { 0 }
            );
            assert_eq!(n("Read retry"), reads);
            assert_eq!(n("Write retry"), writes);
        }
    }
    assert!(original.fault == Fault::Normal && original.snapshot(&c).on);
}

#[test]
fn delayed_outlet_write_follows_role_identity_and_keeps_the_original_deadline() {
    use puck_product::room::{Command, State};
    let old = cfg();
    let mut moved = old.clone();
    moved.plan.roles.switches.swap(0, 1);
    let mut changed = old.clone();
    changed.plan.roles.switches[0].id = "replacement".into();
    let request = Command {
        device: Device::Outlet,
        power: Power::Off,
        slot: 0,
        ..Default::default()
    };
    for next in [&moved, &changed] {
        let mut devices = Equipment::new(&old, TvLink::Independent, true, None);
        devices.outlets.fill(Power::On);
        devices.set_fault(Fault::Slow, 0);
        assert!(devices.submit(request, "", None, 10).is_some());
        assert!(devices.submit(request, "", None, 20).is_none());
        devices.reconfigure(&old, next);
        let mut state = State::default();
        let retained = next.switches()[1].id == old.switches()[0].id;
        assert_eq!(devices.pending().map(|cmd| cmd.slot), retained.then_some(1));
        // A newly added role starts off. Change the state independently
        // to make a wrongly retained write to the old slot visible.
        devices.outlets.fill(Power::On);
        devices.read(&mut state, 2009);
        assert!(devices.outlets.iter().all(|&value| value == Power::On));
        devices.read(&mut state, 2010);
        assert!(devices.pending().is_none());
        assert_eq!(devices.outlets[0], Power::On);
        assert_eq!(
            devices.outlets[1],
            if retained { Power::Off } else { Power::On }
        );
    }
}

#[test]
fn simulator_rejects_incomplete_and_observation_only_commands_without_reserving_a_slot() {
    use puck_product::room::{Command, State};
    let mut devices = Equipment::new(&cfg(), TvLink::Independent, true, None);
    for device in [Device::None, Device::TvInput, Device::Audio, Device::Outlet] {
        let command = Command {
            device,
            slot: u8::MAX,
            ..Default::default()
        };
        assert!(devices.submit(command, "", None, 10).is_none());
        assert!(devices.pending().is_none());
    }
    let request = Command {
        device: Device::Tv,
        power: Power::Off,
        ..Default::default()
    };
    assert!(devices.submit(request, "", None, u64::MAX - 2).is_some());
    let mut state = State::default();
    devices.read(&mut state, u64::MAX - 1);
    assert_eq!(devices.pending(), Some(request));
    devices.read(&mut state, u64::MAX);
    assert!(devices.pending().is_none());
}

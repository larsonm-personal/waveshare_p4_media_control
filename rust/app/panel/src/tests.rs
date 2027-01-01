//! Frozen checksums captured before the UI port. Mix explicit fields so
//! compiler padding, addresses and the build date never enter the fixture.
use super::{
    PageProbe, TouchSurface,
    storage::{Storage, plan},
};
use crate::picture::Element;
use puck_dial::{
    menu::{Outcome, Request, Session},
    model::*,
};

const BASIS: u64 = 14_695_981_039_346_656_037;
fn mix(value: &mut u64, word: u64) {
    *value = (*value ^ word).wrapping_mul(1_099_511_628_211);
}

#[test]
fn menu_edits_and_navigation_history() {
    use Key::*;
    let mut face = Face::default();
    face.settings.dark_after = 75_000;
    face.settings.sleep_after = 210_000;
    face.display_save = DisplaySave::Saved;
    face.restore = Restore::Ready;
    face.network = Some(Default::default());
    face.controls.navigation = true;
    face.sync_settings();
    let mut history = Session::default();
    let mut digest = BASIS;
    let mut do_edit = |face: &mut Face, request| {
        let outcome = face.edit(&mut history, request);
        assert_ne!(outcome, Outcome::RestoreDefaults);
        let s = &face.settings;
        for field in [
            (outcome.consumed()) as u64,
            face.view as u64,
            face.list.position() as u64,
            s.dark_after,
            s.sleep_after,
            s.elapsed as u64,
            s.volume_ring as u64,
            s.show_audio as u64,
            s.show_video as u64,
            face.display_save as u64,
        ] {
            mix(&mut digest, field);
        }
    };
    for key in [
        Settings,
        NetworkInfo,
        PageBack,
        Scenes,
        Favorites,
        PlayerKeypad,
        Settings,
        PageBack,
        Settings,
        VolumeTicks,
        AudioInfo,
        VideoInfo,
        TimeDisplay,
    ] {
        do_edit(&mut face, Request::Press(key));
    }
    for i in 0..32 {
        do_edit(&mut face, Request::Press(ScreenTimeout));
        if i % 3 == 0 {
            do_edit(&mut face, Request::Press(SleepTimeout));
        }
        do_edit(&mut face, Request::Press(ScrollDown));
    }
    for d in [-986, 13, 14, -3, 53, 17, 500, -27] {
        do_edit(&mut face, Request::Scroll(d));
    }
    for key in [PageBack, PlayerKeypad, Settings] {
        do_edit(&mut face, Request::Press(key));
    }
    face.controls.navigation = false;
    do_edit(&mut face, Request::Press(PageBack));
    assert_eq!(face.view, View::Home);
    assert_eq!(digest, 9_153_413_418_749_825_349);
    for key in [Settings, RestoreDefaults, Home] {
        assert_eq!(
            face.edit(&mut history, Request::Press(key)),
            Outcome::Handled
        );
    }
    assert_eq!(face.restore, Restore::Confirm);
    assert_eq!(face.view, View::Settings);
    assert_eq!(
        face.edit(&mut history, Request::Press(CancelDefaults)),
        Outcome::Handled
    );
    assert_eq!(face.restore, Restore::Ready);
    face.edit(&mut history, Request::Press(RestoreDefaults));
    assert_eq!(
        face.edit(&mut history, Request::Press(ConfirmDefaults)),
        Outcome::RestoreDefaults
    );
    assert_eq!(
        face.edit(&mut history, Request::Press(ConfirmDefaults)),
        Outcome::Ignored
    );
}

struct Pages {
    plans: u64,
    targets: u64,
    frame: Storage,
    touch: TouchSurface,
}
impl Pages {
    fn check(&mut self, face: &Face, stride: usize) {
        let map = plan(face, Some(&mut self.frame)).unwrap();
        self.touch.publish(face, map);
        let mut add = |word: u32| mix(&mut self.plans, u64::from(word));
        add(self.frame.ops.len() as u32);
        // Retain the independent pre-port checksum. Only this fixture
        // reconstructs the integer words used by the older renderer.
        for (index, &op) in self.frame.ops.iter().enumerate() {
            let (tag, paint, h, a, b) = match op.element {
                Element::Box {
                    height,
                    radius,
                    fill,
                    edge,
                } => (1, fill, height, edge.unwrap_or(u32::MAX), u32::from(radius)),
                Element::Arc(stroke) => (
                    2,
                    stroke.color,
                    stroke.thickness,
                    stroke.start as u32,
                    stroke.end as u32,
                ),
                Element::Text(label) => {
                    let after = label
                        .follows
                        .map_or(65535, |back| (index - usize::from(back.get())) as u32);
                    let font = label.style;
                    let b = (after << 16) | ((font.spacing as u8 as u32) << 8) | font.align as u32;
                    (3, font.color, 0, 0, b)
                }
                Element::Image(art) => (4, art.color, art.height, art.slot, 0),
                Element::Thumb {
                    height,
                    travel,
                    color,
                } => (5, color, height, travel, u32::from(op.width) / 2),
                Element::List(list) => (6, list.children, list.height, list.position, list.limit),
            };
            for word in [
                tag | u32::from(op.row) << 16,
                op.x as u32,
                op.y as u32,
                op.width.into(),
                paint,
                b,
            ] {
                add(word);
            }
            if let Some(label) = op.label() {
                let text = self.frame.raw(label);
                add(label.style.pixels.into());
                if face.view == View::Network && text == face.build_label {
                    add(u32::MAX);
                } else {
                    add(text.len() as u32);
                    for c in text.bytes() {
                        add(u32::from(c));
                    }
                }
            } else {
                add(h as u32);
                add(a);
            }
        }
        if stride == 0 {
            return;
        }
        let controls = PageProbe::new(face).unwrap();
        for y in (0..466).step_by(stride) {
            for x in (0..466).step_by(stride) {
                let key = controls.at(x, y);
                assert_eq!(self.touch.at(x, y), key, "{:?} at {x},{y}", face.view);
                mix(&mut self.targets, key as u64);
            }
        }
    }

    fn roles(&mut self, f: &mut Face) {
        f.restore = Restore::Hidden;
        f.network = Some(NetworkInfo {
            ssid: "SSID".into(),
            ip: "192.0.2.3".into(),
            webmin: "https://puck.local".into(),
            hint: "Open from phone".into(),
            bars: Some(3),
        });
        f.player_filter.block(Key::Next);
        f.player_filter.block(Key::NavBack);
        f.scene_tiles = [
            ("Movie", Scene::Shield),
            ("Radio", Scene::Phone),
            ("Disc", Scene::Disc),
            ("TV", Scene::Roku),
        ]
        .map(|(name, icon)| SceneTile {
            label: name.into(),
            icon,
            selected: icon == Scene::Shield,
        });
        f.active = Scene::Disc;
        let p = f.pages_mut();
        p.scenes.tiles = [Key::Scene3, Key::Scene1, Key::Scene4, Key::Scene2];
        p.favorites.labels = ["Power", "Disc", "Sound", "TV"].map(String::from);
        p.favorites.ring = [Key::IrTop, Key::EquipmentRight, Key::Play, Key::Previous];
        for j in 0..8 {
            let stride = if j == 0 { 1 } else { 11 };
            let odd = j % 2 != 0;
            f.controls = Controls {
                volume: !odd,
                playback: j % 4 < 2,
                navigation: j < 5,
            };
            f.notice = if odd { "Issue" } else { "" }.into();
            f.progress = (j < 4).then(|| PlaybackProgress {
                percent: j * 33,
                label: "1:03".into(),
                ..Default::default()
            });
            f.warning = j % 3 == 0;
            f.muted = odd;
            f.media_format = if j % 3 == 0 { "" } else { "Atmos" }.into();
            f.remote = [
                RemoteState::Unpaired,
                RemoteState::Saved,
                RemoteState::Ready,
                RemoteState::Active,
            ][j as usize % 4];
            f.step_action = [Key::ArmStep, Key::CancelStep, Key::None][j as usize % 3];
            f.observer_settings = odd;
            f.standalone_keypad = j > 3;
            f.highlight = if odd { Key::NavLeft } else { Key::Play };
            f.pages_mut().keypad.transport = match j {
                0..4 => Key::Play,
                4 => Key::PauseOnly,
                5 => Key::None,
                _ => Key::PlayOnly,
            };
            f.can_turn_off = odd;
            f.can_retry_off = j > 4;
            f.scene_pending = j == 3;
            if j == 5 {
                f.scene_tiles[2].label.clear();
                let p = f.pages_mut();
                p.keypad.regions.done.1 = 0;
                p.scenes.bottom_bar.1 = 30;
                p.remote.active = Key::None;
            }
            f.view = View::Home;
            f.volume_only = true;
            self.check(f, stride);
            f.volume_only = false;
            f.observer = "Dining room".into();
            self.check(f, stride);
            f.view = View::Playback;
            self.check(f, stride);
            f.observer.clear();
            for page in [
                View::Favorites,
                View::Step,
                View::Scenes,
                View::Keypad,
                View::Remote,
                View::Network,
            ] {
                f.view = page;
                self.check(f, stride);
            }
        }
    }

    fn menus(&mut self, f: &mut Face) {
        f.menu.title = "Devices".into();
        f.choices.title = "Controls".into();
        for i in 0..12 {
            let mut row = Row::new(
                format!("Action {i}"),
                if i % 3 == 0 { "" } else { "Note" },
                i % 2 != 0,
            );
            row.local_only = i == 3;
            if i < 4 {
                f.menu.rows[i] = row.clone();
            }
            f.choices.rows.push(row);
        }
        f.choices.cursor = Some(4);
        f.choices.current = Some(3);
        for page in [
            View::Choices,
            View::Shortcuts,
            View::Pairing,
            View::Browser,
            View::Switches,
        ] {
            f.view = page;
            let source = f.menu_source() as usize;
            for j in 0..4 {
                f.list = ListWindow {
                    first: j,
                    count: 12,
                    offset: if f.choice_list() { j as i32 * 13 } else { 0 },
                };
                let menu = &mut f.pages_mut().menus[source];
                menu.select = j != 2;
                menu.back = if j % 2 == 0 {
                    Key::Back
                } else {
                    Key::CloseMenu
                };
                self.check(f, if j == 0 { 1 } else { 7 });
            }
        }
        for screen in [Screen::Dark, Screen::Asleep] {
            f.screen = screen;
            f.observer.clear();
            self.check(f, 1);
            f.observer = "Guest".into();
            f.observer_settings = false;
            self.check(f, 3);
            f.observer_settings = true;
            self.check(f, 3);
        }
    }
}

#[test]
fn page_plans_and_active_controls() {
    let mut pages = Pages {
        plans: BASIS,
        targets: BASIS,
        frame: Storage::default(),
        touch: TouchSurface::default(),
    };
    let mut f = Face {
        source: "Receiver".into(),
        volume: "18.0".into(),
        units: "dB".into(),
        ..Default::default()
    };
    pages.check(&f, 1);
    f.handsets[1] = true;
    f.scene_tiles[1].label = "Disc".into();
    f.scene_tiles[3].label = "Games".into();
    f.pages_mut().home.labels = ["One", "Two", "Three", "Four"].map(String::from);
    f.equipment_block = [Some("Busy"), None, Some("Unsupported"), None];
    f.audio = "Audio".into();
    f.video = "Video".into();
    f.preset = "Preset".into();
    f.notice = "Observe".into();
    f.detail = "Two lines".into();
    f.settings.theme = Theme {
        background: Some(0x123456),
        highlight: Some(0x230011),
        track: Some(0xba1234),
        on_accent: Some(0xffee00),
        border: Some(0xaa5500),
        button: Some(0x113322),
        button_radius: 2,
        ..Default::default()
    };
    f.pages_mut().home.regions = RingRegions {
        center: 93,
        sectors: [
            Sector(112, 224, 327, 57),
            Sector(114, 228, 59, 137),
            Sector(144, 233, 149, 187),
            Sector(134, 224, 189, 302),
        ],
    };
    // Exercise page projection with every kind of action, including keys
    // that cannot be assigned to a ring in a configuration file.
    let all = [
        Key::None,
        Key::Home,
        Key::Scenes,
        Key::Settings,
        Key::Off,
        Key::Scene1,
        Key::Scene2,
        Key::Scene3,
        Key::Scene4,
        Key::Mute,
        Key::Quieter,
        Key::Louder,
        Key::Motion,
        Key::Power,
        Key::Wake,
        Key::ScrollUp,
        Key::ScrollDown,
        Key::ScreenTimeout,
        Key::SleepTimeout,
        Key::TimeDisplay,
        Key::VolumeTicks,
        Key::AudioInfo,
        Key::VideoInfo,
        Key::Remotes,
        Key::Back,
        Key::Row1,
        Key::Row2,
        Key::Row3,
        Key::Row4,
        Key::Row5,
        Key::SaveDisplay,
        Key::ConnectRemote,
        Key::UseRemote,
        Key::ControlShield,
        Key::ScreenOff,
        Key::NavUp,
        Key::NavDown,
        Key::NavLeft,
        Key::NavRight,
        Key::NavBack,
        Key::NavHome,
        Key::Select,
        Key::Previous,
        Key::Next,
        Key::Play,
        Key::PlayOnly,
        Key::PauseOnly,
        Key::IrTop,
        Key::IrRight,
        Key::IrBottom,
        Key::IrLeft,
        Key::EquipmentTop,
        Key::EquipmentRight,
        Key::EquipmentBottom,
        Key::EquipmentLeft,
        Key::RestoreDefaults,
        Key::ConfirmDefaults,
        Key::CancelDefaults,
        Key::Switches,
        Key::Shortcuts,
        Key::PlayerKeypad,
        Key::RetryOff,
        Key::ArmStep,
        Key::CancelStep,
        Key::PairEquipment,
        Key::NetworkInfo,
        Key::FullRemote,
        Key::ReceiverHandset,
        Key::TvHandset,
        Key::DiscHandset,
        Key::ShieldHandset,
        Key::HandsetZoom,
        Key::PageBack,
        Key::DisplayRows,
        Key::CloseMenu,
        Key::CancelScene,
        Key::Favorites,
    ];
    for (i, key) in all.into_iter().enumerate() {
        let layout = f.pages_mut();
        layout.home.ring.fill(key);
        layout.full_remote = if i % 2 != 0 {
            Key::TvHandset
        } else {
            Key::DiscHandset
        };
        for j in 0..4 {
            f.controls = Controls {
                volume: j != 0,
                playback: j % 2 != 0,
                navigation: j >= 2,
            };
            f.playback_known = j >= 2;
            f.playing = j % 2 != 0;
            f.progress = Some(PlaybackProgress {
                percent: j * 32,
                label: "1:03".into(),
                ..Default::default()
            });
            f.level = i as i32;
            f.muted = j == 1;
            f.settings.show_audio = j % 2 != 0;
            f.settings.show_video = j < 2;
            pages.check(&f, if i % 13 == 0 && j == 0 { 13 } else { 0 });
        }
    }
    f.view = View::Settings;
    f.has_pairing = true;
    f.has_switches = true;
    f.has_shortcuts = true;
    f.has_remotes = true;
    f.network = Some(NetworkInfo::default());
    f.display_save = DisplaySave::Ready;
    f.restore = Restore::Ready;
    f.sync_settings();
    for pos in (0..=f.list.limit()).step_by(3) {
        f.list.set(pos);
        f.restore = Restore::Ready;
        pages.check(&f, if pos == 21 { 1 } else { 17 });
        assert_eq!(pages.touch.at(233, 410), Key::PageBack);
        f.restore = Restore::Confirm;
        pages.check(&f, 29);
    }
    f.restore = Restore::Failed;
    f.display_save = DisplaySave::Failed;
    // Also cover a custom footer that always opens Scenes.
    assert_eq!(f.pages.settings.bottom, Key::PageBack);
    f.pages_mut().settings.bottom = Key::Scenes;
    f.settings.elapsed = true;
    f.settings.dark_after = 45000;
    f.settings.sleep_after = 1800000;
    pages.check(&f, 9);
    assert_eq!(pages.touch.at(233, 410), Key::Scenes);
    f.display_save = DisplaySave::Saved;
    pages.check(&f, 13);
    pages.roles(&mut f);
    pages.menus(&mut f);
    assert_eq!(
        (pages.plans, pages.targets),
        (3_104_981_807_939_596_181, 6_024_806_979_662_697_391)
    );
}

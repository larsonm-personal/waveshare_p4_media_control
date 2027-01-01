#![cfg(feature = "graphics")]
//! Compare partial redraws, full surfaces, and delayed Webmin readers.
//! The two frozen checksums come from the independent pre-port renderer.
use json_values::{Json, JsonExt, json};
use puck_config::handsets;
use puck_controller::live::{Handset, Remotes};
use puck_controller::view::EncodedCommands;
use puck_controller::view::commands;
use puck_controller::view::frame_commands;
use puck_controller::view::vectors;
use puck_dial::model::*;
use puck_panel::Area;
use puck_panel::Drawing;
use puck_panel::Edge;
use puck_panel::Point;
use puck_panel::Presenter;
use puck_panel::lvgl::{self, Canvas, Metrics, Runtime, Widget};
use std::{fmt::Write, rc::Rc, sync::Arc};

const OFFSET: u64 = 14_695_981_039_346_656_037;
fn mix(sum: u64, n: u64) -> u64 {
    (sum ^ n).wrapping_mul(1_099_511_628_211)
}

fn sample() -> Face {
    let mut f = Face {
        controls: Controls {
            volume: true,
            playback: true,
            navigation: true,
        },
        source: "Media Player".into(),
        audio: "Dolby Digital +".into(),
        detail: "5.1   48 kHz".into(),
        video: "4K   60 Hz".into(),
        progress: Some(PlaybackProgress {
            label: "01:32".into(),
            percent: 43,
            ..Default::default()
        }),
        playing: true,
        playback_known: true,
        has_shortcuts: true,
        has_pairing: true,
        has_switches: true,
        has_remotes: true,
        network: Some(NetworkInfo {
            ssid: "Laboratory".into(),
            ip: "192.0.2.17".into(),
            webmin: "lab.invalid".into(),
            hint: "Connected".into(),
            bars: Some(3),
        }),
        restore: Restore::Ready,
        display_save: DisplaySave::Ready,
        remote: RemoteState::Active,
        active: Scene::Shield,
        handsets: [true; 4],
        ..Default::default()
    };
    f.show_db(-43.5);
    f.scene_tiles = [
        ("Player", Scene::Shield),
        ("Disc", Scene::Disc),
        ("TV", Scene::Roku),
        ("Phone", Scene::Phone),
    ]
    .map(|(label, icon)| SceneTile {
        label: label.into(),
        icon,
        selected: icon == Scene::Shield,
    });
    f.menu.title = "Actions".into();
    f.menu.rows =
        std::array::from_fn(|i| Row::new(format!("Action {}", i + 1), "Press to select", true));
    f.sync_settings();
    f
}

fn populate(f: &mut Face, count: usize) {
    f.choices.title = "Choose a source".into();
    f.choices.current = Some(2);
    f.choices.cursor = Some(4);
    f.choices.rows = (1..=count)
        .map(|i| Row::new(format!("Source {i}"), "Ready for pairing", false))
        .collect();
    f.list = ListWindow {
        first: 1,
        count,
        offset: 20,
    };
}

fn load(role: &str) -> Option<Handset> {
    let buttons = (40..1060)
        .step_by(100)
        .map(|y| {
            json!({
                "id": format!("test{y}"),
                "label": "Key",
                "polygon": [[199, y], [267, y], [267, y + 58], [199, y + 58]],
                "action": { "action": "remote.key", "key": "up" }
            })
        })
        .collect::<Vec<_>>();
    let profile = handsets::parse(&json!({
        "version": 1,
        "id": "test",
        "revision": 1,
        "device": role,
        "name": "Test receiver",
        "image": {
            "width": 466, "height": 1110, "file": "face.svg",
            "source": "Test", "sha256": "0".repeat(64)
        },
        "buttons": buttons,
    }))
    .unwrap();
    Some(Handset {
        profile,
        svg: Arc::new(|| Some("synthetic".into())),
        current: None,
    })
}

fn image(canvas: &mut Canvas<'_>, p: Point, width: i32) {
    let height = (1110 * width + 233) / 466;
    canvas.rect(Area::rect(p.x, p.y, width, height), 3, 0x385b36, None);
}

// The pre-port JSON writer emitted ASCII, including surrogate pairs.
fn encoded(commands: &Json) -> String {
    let mut text = String::new();
    for c in commands.to_string().chars() {
        if c.is_ascii() {
            text.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                write!(text, "\\u{unit:04x}").unwrap();
            }
        }
    }
    text
}

struct Panel<'a> {
    widget: Widget,
    presenter: Presenter,
    screen: lvgl::Screen<'a>,
}
impl<'a> Panel<'a> {
    fn new(runtime: &'a Runtime, rows: i32) -> Self {
        let screen = lvgl::Screen::panel(runtime, rows);
        let presenter = Presenter::default();
        let mut widget = screen.widget(Area::FULL);
        widget.custom_image(image);
        Self {
            widget,
            presenter,
            screen,
        }
    }
    fn publish(&mut self, face: &Face, full: bool) -> bool {
        self.screen.select();
        let view = &mut self.presenter;
        if full {
            *view = Presenter::default();
        }
        let changed = view.record(face, None, &Metrics).unwrap();
        self.widget.set_frame(view);
        if full || changed && face.overlay.is_some() {
            self.widget.redraw();
        } else if changed {
            for &area in view.damage() {
                self.widget.invalidate(area);
            }
        }
        changed
    }
    fn render(&self) {
        self.screen.select();
        self.screen.reset(false);
        self.screen.refresh();
    }
    fn compare(&self, expected: &Self, name: &str, rows: i32) {
        let want = expected.screen.pixels();
        let got = self.screen.pixels();
        if *want != *got {
            let index = want
                .iter()
                .zip(got.iter())
                .position(|(w, g)| w != g)
                .unwrap()
                / 2;
            panic!(
                "{name} at {rows} rows, first mismatch ({},{})",
                index % 466,
                index / 466
            );
        }
    }
}

struct Comparison<'a> {
    plain: Panel<'a>,
    local: Panel<'a>,
    viewer: Panel<'a>,
    rows: i32,
    pixels: u64,
    web: u64,
}
impl<'a> Comparison<'a> {
    fn new(runtime: &'a Runtime, rows: i32) -> Self {
        let plain = Panel::new(runtime, 466);
        let local = Panel::new(runtime, rows);
        let viewer = Panel::new(runtime, rows);
        Self {
            plain,
            local,
            viewer,
            rows,
            pixels: OFFSET,
            web: OFFSET,
        }
    }

    fn draw(&mut self, name: &str, face: &Face, project: bool) {
        self.plain.publish(face, true);
        self.plain.render();
        if face.view != View::Network {
            let frame = self.plain.screen.pixels();
            let (pixels, tail) = frame.as_chunks::<2>();
            assert!(tail.is_empty());
            for &bytes in pixels {
                self.pixels = mix(self.pixels, u64::from(u16::from_le_bytes(bytes)));
            }
        }
        let before = self.local.presenter.usage();
        let changed = self.local.publish(face, false);
        self.local.render();
        self.local.compare(&self.plain, name, self.rows);
        if !changed {
            assert_eq!(self.local.screen.stats().submitted, 0, "{name}");
        }
        let view = &mut self.local.presenter;
        assert_eq!(view.usage().viewers, before.viewers);
        if !project {
            return;
        }
        if changed {
            assert!(commands(view).is_err());
        }
        let reused = view.reuse_viewer();
        if changed && face.view == View::Home {
            assert!(reused);
        }
        view.prepare_viewer(&Metrics);
        let expected = vectors(face, &Metrics).unwrap();
        if face.view != View::Network {
            for byte in encoded(&expected).bytes() {
                self.web = mix(self.web, u64::from(byte));
            }
        }
        assert_eq!(commands(view).unwrap(), expected);
        let capture = view.capture_viewer().unwrap();
        assert_eq!(frame_commands(&capture), expected);
        let encoded_commands = EncodedCommands::new(&capture);
        assert_eq!(
            encoded_commands.as_bytes(),
            serde_json::to_vec(&expected).unwrap()
        );
        for serial in [7, 8] {
            let mut data = json!({"dial":{"serial":serial,"paint":4,"version":"A","label":"a\"b"},"pairing":serial==7,"message":"Next\nline"});
            data["dial"]["external\"key"] = json!({"escaped":"},\"commands\":[2]\\"});
            data["\nmetadata"] = json!([serial, "a:b", "\u{00B0}"]);
            let encoded = encoded_commands.response(data.clone()).unwrap();
            assert_eq!(encoded.serial, serial);
            data["dial"]["commands"] = expected.clone();
            assert_eq!(
                serde_json::from_slice::<Json>(&encoded.bytes).unwrap(),
                data
            );
        }
        let controls = json!({"page":"settings","row":12.5, "label":"line\n\"two\""});
        let handsets =
            json!({"roles":["tv"],"revision":"v2","views":{"tv":{"x":0.25,"y":0,"scale":1.5}}});
        for (serial, pairing) in [(8, true), (9, false)] {
            let stamp = puck_policy::room::View {
                controls: 17,
                serial,
                picture: 4,
            };
            let reply = encoded_commands
                .dial(&controls, stamp, &handsets, pairing)
                .unwrap();
            assert_eq!(reply.serial, serial);
            let mut header = controls.clone();
            header.set("serial", serial);
            header.set("version", "17");
            header.set("paint", 4);
            header["handsets"] = handsets.clone();
            let dashboard = encoded_commands
                .response(json!({"dial":header,"pairing":pairing}))
                .unwrap();
            assert_eq!(
                serde_json::from_slice::<Json>(&reply.bytes).unwrap(),
                serde_json::from_slice::<Json>(&dashboard.bytes).unwrap()
            );
        }
        assert!(
            encoded_commands
                .dial(
                    &json!({"version":"old"}),
                    Default::default(),
                    &handsets,
                    false
                )
                .is_err()
        );
        assert!(encoded_commands.response(json!({"dial":{}})).is_err());
        assert!(
            encoded_commands
                .response(json!({"dial":{"serial":1,"commands":[1]}}))
                .is_err()
        );
        view.prepare_viewer(&Metrics);
        let stats = view.usage();
        assert_eq!(stats.viewers, before.viewers + usize::from(changed));
        if name.starts_with("Stress") {
            assert!(stats.web > stats.panel);
            assert_eq!(reused, name == "Stress last row");
        }
        self.viewer.widget.extra(Box::new(move |canvas| {
            let clip = canvas.clip();
            capture.commands().replay(canvas);
            assert_eq!(clip, canvas.clip());
        }));
        self.viewer.widget.redraw();
        self.viewer.render();
        self.viewer.compare(&self.plain, name, self.rows);
        for cull in [false, true] {
            self.local.widget.set_culling(cull);
            self.local.widget.redraw();
            self.local.render();
            self.local.compare(&self.plain, name, self.rows);
        }
    }
    fn capture(&mut self, name: &str, f: &Face) {
        self.draw(name, f, true);
    }

    fn handset(&mut self) {
        let mut f = sample();
        let mut panel = Remotes::new(Some(Box::new(load)));
        let selected = json!({"profile":"test","revision":1});
        panel.configure(&json!({"receiver":selected,"tv":selected}));
        panel.request(Key::FullRemote);
        panel.update_view(&mut f, None);
        self.capture("Picker", &f);
        panel.request(Key::ReceiverHandset);
        panel.update_view(&mut f, None);
        assert!(panel.viewing());
        assert_eq!(f.pages.layout.handset.back, "Close");
        self.capture("Handset", &f);
        for y in (110..310).step_by(10) {
            panel.pointer(Edge::Down, Point { x: 233, y });
            panel.process();
            if panel.marked() {
                break;
            }
            panel.pointer(Edge::Lost, Point::default());
            panel.process();
        }
        assert!(panel.marked());
        panel.update_view(&mut f, None);
        self.capture("Handset press", &f);
        panel.pointer(Edge::Lost, Point::default());
        panel.process();
        panel.turn(3);
        panel.feedback("Sent");
        panel.update_view(&mut f, None);
        self.capture("Handset scrolled", &f);

        // A viewer can hold its own vector copy for as long as it needs,
        // even after the dial has released the raster it was describing.
        let art = panel.art().unwrap();
        let previous = Rc::downgrade(&art);
        let old = art.serial;
        let slow = self.local.presenter.capture_viewer().unwrap();
        let expected = commands(&self.local.presenter).unwrap();
        panel.request(Key::ReceiverHandset);
        panel.update_view(&mut f, None);
        assert_ne!(panel.art().unwrap().serial, old);
        self.capture("Replaced handset", &f);
        drop(art);
        assert!(previous.upgrade().is_none());
        assert_eq!(frame_commands(&slow), expected);
        panel.close(&mut f);
        let mut overlay = Overlay {
            installed: f.handsets,
            title: "Remote".into(),
            scale: "1x".into(),
            feedback: "Feedback".into(),
            ..Default::default()
        };
        overlay.bounds.1 = f.pages.layout.handset.window_height();
        overlay.max_y = overlay.bounds.1;
        f.overlay = Some(overlay);
        self.capture("Editor viewer", &f);
    }

    // Keep the old fixture checksums intact and separately exercise the
    // first and last pixel of a row, a reversal and a jump to the end.
    fn scroll_damage(&mut self, page: View) {
        let mut face = sample();
        face.view = page;
        if page == View::Choices {
            populate(&mut face, 12);
        }
        face.list.set(0);
        self.draw("scroll start", &face, false);
        let height = face.list_layout().geometry.height * ListWindow::VISIBLE as i32;
        let full_strip = (DIAMETER * height) as u32;
        let row = puck_dial::gestures::UNITS;
        for position in [1, 8, row - 1, row, row + 1, row / 2, face.list.limit(), 0] {
            face.list.set(position);
            let step = format!("{page:?} position {position}");
            self.draw(&step, &face, false);
            if self.rows < DIAMETER {
                let pixels = self.local.screen.stats().submitted;
                assert!(
                    pixels < full_strip,
                    "{step} sent {pixels} pixels for a {full_strip} pixel strip"
                );
            }
        }
    }

    fn fixtures(&mut self) {
        for page in [
            View::Home,
            View::Favorites,
            View::Scenes,
            View::Settings,
            View::Network,
            View::Remote,
            View::Keypad,
            View::Browser,
            View::Step,
        ] {
            let mut f = sample();
            f.view = page;
            if page == View::Browser {
                f.list = ListWindow::new(12);
            }
            self.capture(&format!("{page:?}"), &f);
        }
        let mut f = sample();
        f.volume_only = true;
        self.capture("Denon", &f);
        f = sample();
        f.observer = "Observer".into();
        f.media_format = "5.1".into();
        self.capture("Observer", &f);
        f.view = View::Playback;
        self.capture("Playback", &f);
        f = sample();
        f.view = View::Choices;
        populate(&mut f, 8);
        self.capture("Choices", &f);
        f.view = View::Pairing;
        self.capture("Pairing", &f);
        f = sample();
        f.view = View::Settings;
        f.list.pixels(89);
        self.capture("Settings mid-drag", &f);
        f.list.pixels(1 << 16);
        self.capture("Settings end", &f);
        f = sample();
        f.muted = true;
        f.notice = "Audio off".into();
        self.capture("Home muted", &f);
        f = sample();
        f.settings.theme.readout_size = 36;
        f.settings.theme.label_size = 20;
        f.source = "Large \u{e9}cran \u{1f508} - a source longer than a line".into();
        f.detail = "Line\r\n break".into();
        self.capture("Home long UTF-8", &f);
        self.handset();

        f = sample();
        f.view = View::Pairing;
        populate(&mut f, 128);
        self.capture("Stress 128 rows", &f);
        f.list.pixels(1 << 16);
        self.capture("Stress last row", &f);
        // An off-screen line with the same byte count still needs new
        // measurements. Abandon an in-progress fit, then scroll again.
        f.choices.rows[0].title = "Source X".into();
        {
            let view = &mut self.local.presenter;
            for shift in [0, -29] {
                f.list.pixels(shift);
                assert!(view.record(&f, None, &Metrics).unwrap());
                assert!(!view.reuse_viewer());
            }
            view.prepare_viewer(&Metrics);
            assert_eq!(commands(view).unwrap(), vectors(&f, &Metrics).unwrap());
        }

        f = sample();
        f.screen = Screen::Dark;
        self.capture("Dark", &f);
        f.screen = Screen::Asleep;
        self.capture("Asleep", &f);
        f = sample();
        self.capture("Wake", &f);
        f.show_db(-44.);
        self.capture("Half dB", &f);
        f.show_db(-41.);
        self.capture("Three dB", &f);
        f.progress.as_mut().unwrap().label = "01:33".into();
        self.capture("Clock", &f);
        f.view = View::Settings;
        self.capture("Before scroll", &f);
        f.list.pixels(23);
        self.capture("Scroll 23", &f);
        f.list.pixels(-23);
        self.capture("Reverse 23", &f);
        f.restore = Restore::Confirm;
        self.capture("Confirmation", &f);
        f = sample();
        self.capture("Restore", &f);
        f.settings.theme.text = 0xb4d312;
        f.settings.theme.accent = 0x3d7281;
        f.settings.theme.readout_size = 36;
        f.settings.theme.label_size = 16;
        self.capture("Theme", &f);
        f.progress = None;
        self.capture("No progress", &f);
        f.settings.volume_ring = false;
        self.capture("No meter", &f);
        f.notice = "Temporary".into();
        self.capture("Notice", &f);
        f.notice.clear();
        self.capture("Expired", &f);
        f = sample();
        f.show_db(-38.);
        self.local.publish(&f, false);
        f.view = View::Settings;
        self.local.publish(&f, false);
        f = sample();
        f.show_db(-55.);
        self.capture("Skipped paints", &f);

        f = sample();
        for db in (-160..=36).chain((-160..=36).rev().step_by(3)) {
            f.show_db(f64::from(db) * 0.5);
            self.draw(&format!("level {db}"), &f, false);
        }
        f = sample();
        f.view = View::Settings;
        for shift in [3, 13, 29, 44, 119, 96, -57, -131, -1, -93, -122] {
            f.list.pixels(shift);
            self.draw(&format!("step {shift}"), &f, false);
        }
        assert_eq!(
            (self.pixels, self.web),
            (15_869_926_399_978_436_757, 11_140_107_535_932_689_361)
        );
    }
}

fn retained_panel_is_independent(runtime: &Runtime, rows: i32) {
    let mut display = Panel::new(runtime, rows);
    let mut reference = Panel::new(runtime, rows);
    let mut face = sample();
    display.publish(&face, false);
    reference.publish(&face, true);
    reference.render();

    // Delay the first physical refresh while the room records several more
    // updates. Reusing either of the original buffers must not change the
    // published frame or its label memory. The viewer follows the new one.
    for db in [-53., -25., -64.] {
        face.show_db(db);
        let current = &mut display.presenter;
        assert!(current.record(&face, None, &Metrics).unwrap());
        assert!(current.reuse_viewer());
        assert_eq!(
            commands(current).unwrap(),
            vectors(&face, &Metrics).unwrap()
        );
    }
    display.widget.redraw();
    display.render();
    display.compare(&reference, "held through three updates", rows);
    display.widget.set_frame(&display.presenter);
    display.widget.redraw();
    display.render();
    reference.publish(&face, true);
    reference.render();
    display.compare(&reference, "published latest", rows);
}

fn preview_fits_only_changed_labels() {
    use puck_panel::PreviewRenderer;
    use std::cell::Cell;
    let mut face = sample();
    face.view = View::Pairing;
    populate(&mut face, 128);
    let acquisitions = Cell::new(0);
    let lock = || acquisitions.set(acquisitions.get() + 1);
    let mut renderer = PreviewRenderer::new(&Metrics);
    let labels = renderer.render(&face, lock).unwrap();
    assert!(labels.labels().any(|(_, text)| text == "Source 1"));
    assert_eq!(acquisitions.get(), 1);
    for shift in [1, 19, 250, 65536, -29] {
        face.list.pixels(shift);
        renderer.render(&face, lock).unwrap();
    }
    assert_eq!(acquisitions.get(), 1, "moving a list should reuse text");

    // The first row is outside the panel but remains available in Webmin.
    face.choices.rows[0].title = "Source X".into();
    let updated = renderer.render(&face, lock).unwrap();
    assert!(updated.labels().any(|(_, text)| text == "Source X"));
    assert_eq!(acquisitions.get(), 2);
}

#[test]
fn a_widget_uses_its_own_screen_even_when_another_is_selected() {
    let runtime = Runtime::init();
    let first = lvgl::Screen::panel(&runtime, 32);
    let second = lvgl::Screen::panel(&runtime, 32);
    first.background(0);
    second.background(0);
    first.refresh();
    second.refresh();
    let before = first.pixels();
    assert_eq!(before.as_ref(), second.pixels().as_ref());

    second.select();
    let mut widget = first.widget(Area::FULL);
    widget.extra(Box::new(|canvas| {
        canvas.rect(Area::rect(16, 16, 40, 40), 0, 0xff0000, None);
    }));
    widget.redraw();
    first.refresh();
    second.refresh();
    assert!(first.pixels() != before);
    assert!(second.pixels() == before);

    // LVGL deletes all children with the display. The Rust owner can
    // outlive it, and must not invalidate or delete the child again.
    drop(first);
    widget.redraw();
    drop(widget);
    second.refresh();
    assert!(second.pixels() == before);
}

#[test]
fn surfaces_and_webmin_match_at_all_band_sizes() {
    let runtime = Runtime::init();
    preview_fits_only_changed_labels();
    for rows in [50, 96, 128, 466] {
        retained_panel_is_independent(&runtime, rows);
        let mut comparison = Comparison::new(&runtime, rows);
        comparison.fixtures();
        comparison.scroll_damage(View::Settings);
        comparison.scroll_damage(View::Choices);
    }
}

#[test]
fn retained_drawing_only_paints_its_own_revision() {
    use puck_panel::lvgl::{Artwork, raw::Handle};
    use std::cell::Cell;

    #[derive(Default)]
    struct Counter(Cell<usize>);

    impl Artwork for Counter {
        unsafe fn draw(&self, _: Handle, _: i32, _: i32, _: i32) {
            self.0.set(self.0.get() + 1);
        }
    }

    let runtime = Runtime::init();
    let mut surface = Panel::new(&runtime, 96);
    let mut face = sample();
    let mut panel = Remotes::new(Some(Box::new(load)));
    panel.configure(&json!({"receiver":{"profile":"test","revision":1}}));
    panel.request(Key::ReceiverHandset);
    panel.update_view(&mut face, None);
    let serial = panel.art().unwrap().serial;
    let calls = Rc::new(Counter::default());
    surface
        .widget
        .art(Some((serial.wrapping_sub(1), calls.clone())));
    surface.publish(&face, true);
    surface.render();
    assert_eq!(calls.0.get(), 0);
    surface.widget.art(Some((serial, calls.clone())));
    surface.widget.redraw();
    surface.render();
    assert!(calls.0.get() > 0);
    let weak = Rc::downgrade(&calls);
    drop(calls);
    surface.widget.art(None);
    assert!(weak.upgrade().is_none());
}

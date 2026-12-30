#![cfg(feature = "graphics")]
//! Compare partial redraws, full surfaces, and delayed Webmin readers.
//! The two frozen checksums come from the independent pre-port renderer.
use puck_policy::model::*;
use puck_product::{
    config::handsets,
    display::{
        Area, Drawing, Edge, EncodedCommands, Point, Presenter, commands, frame_commands, vectors,
    },
    live::{Handset, Remotes},
    lvgl::{self, Canvas, Metrics, Runtime, Widget},
    prelude::{Json, JsonExt, json},
};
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
        time: "01:32".into(),
        progress: 43,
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
            bars: 3,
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

fn populate(f: &mut Face, count: i32) {
    f.choices.title = "Choose a source".into();
    f.choices.current = 2;
    f.choices.cursor = 4;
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
    let buttons=(40..1060).step_by(100).map(|y|json!({
        "id":format!("test{y}"),"label":"Key","polygon":[[199,y],[267,y],[267,y+58],[199,y+58]],
        "action":{"action":"remote.key","key":"up"}
    })).collect::<Vec<_>>();
    let profile=handsets::parse(&json!({
        "version":1,"id":"test","revision":1,"device":role,"name":"Test receiver",
        "image":{"width":466,"height":1110,"file":"face.svg","source":"Test","sha256":"0".repeat(64)},
        "buttons":buttons,
    })).unwrap();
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
    presenter: lvgl::Shared,
    screen: lvgl::Screen<'a>,
}
impl<'a> Panel<'a> {
    fn new(runtime: &'a Runtime, rows: i32) -> Self {
        let screen = lvgl::Screen::panel(runtime, rows);
        let presenter = lvgl::Shared::default();
        // SAFETY: the selected display and the runtime outlive widget.
        let mut widget = unsafe { Widget::active(presenter.clone(), None) };
        widget.custom_image(image);
        Self {
            widget,
            presenter,
            screen,
        }
    }
    fn publish(&self, face: &Face, full: bool) -> bool {
        self.screen.select();
        let mut view = self.presenter.borrow_mut();
        if full {
            *view = Presenter::default();
        }
        let changed = view.record(face, None, &Metrics).unwrap();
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
        local.presenter.borrow_mut().instrument(true);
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
        let before = self.local.presenter.borrow().usage();
        let changed = self.local.publish(face, false);
        self.local.render();
        self.local.compare(&self.plain, name, self.rows);
        if !changed {
            assert_eq!(self.local.screen.stats().submitted, 0, "{name}");
        }
        let mut view = self.local.presenter.borrow_mut();
        assert_eq!(view.usage().viewers, before.viewers);
        if !project {
            return;
        }
        if changed {
            assert!(commands(&view).is_err());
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
        assert_eq!(commands(&view).unwrap(), expected);
        let capture = view.capture_viewer().unwrap();
        assert_eq!(frame_commands(&capture), expected);
        let encoded_commands = EncodedCommands::new(&capture);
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
        drop(view);
        self.viewer.widget.extra(Box::new(move |canvas| {
            let clip = canvas.clip();
            capture.replay(canvas);
            assert_eq!(clip, canvas.clip());
        }));
        self.viewer.widget.redraw();
        self.viewer.render();
        self.viewer.compare(&self.plain, name, self.rows);
        for cull in [false, true] {
            self.local.presenter.borrow_mut().instrument(cull);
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
        let slow = self.local.presenter.borrow().capture_viewer().unwrap();
        let expected = commands(&self.local.presenter.borrow()).unwrap();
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
            let mut view = self.local.presenter.borrow_mut();
            for shift in [0, -29] {
                f.list.pixels(shift);
                assert!(view.record(&f, None, &Metrics).unwrap());
                assert!(!view.reuse_viewer());
            }
            view.prepare_viewer(&Metrics);
            assert_eq!(commands(&view).unwrap(), vectors(&f, &Metrics).unwrap());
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
        f.time = "01:33".into();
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
        f.progress = -1;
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
            (6_948_574_954_282_898_676, 1_378_365_937_365_792_932)
        );
    }
}

#[test]
fn surfaces_and_webmin_match_at_all_band_sizes() {
    let runtime = Runtime::init();
    for rows in [50, 96, 128, 466] {
        Comparison::new(&runtime, rows).fixtures();
    }
}

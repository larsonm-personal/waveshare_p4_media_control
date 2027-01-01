//! Deterministic panel replay, with optional browser projection. Measure
//! only the owner turn through the last LVGL band. No timing gate.
#![warn(clippy::undocumented_unsafe_blocks)]
use json_values::{Json, JsonExt, json};
use puck_config::{Installed, files::factory};
use puck_controller::live::*;
use puck_controller::replay::{Turn, sample};
use puck_controller::view::PageDraft;
use puck_controller::view::PreviewBody;
use puck_controller::view::commands;
use puck_controller::view::frame_commands;
use puck_dial::model::{self, DIAMETER, Key, Power, Settings};
use puck_panel::Area;
use puck_panel::lvgl::{Metrics, Runtime, Screen, Widget};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    time::Instant,
};

// This binary counts Rust heap requests only. LVGL and the C runtime use
// their own allocators. Count a resize as a request for the new size.
struct Counted;
#[derive(Default, Clone, Copy)]
struct Heap {
    calls: usize,
    bytes: usize,
}
thread_local! {static COUNTER:Cell<Option<Heap>>=const{Cell::new(None)};}
fn count(bytes: usize) {
    let _ = COUNTER.try_with(|c| {
        if let Some(h) = c.get() {
            c.set(Some(Heap {
                calls: h.calls.saturating_add(1),
                bytes: h.bytes.saturating_add(bytes),
            }));
        }
    });
}
// SAFETY: forward every pointer, layout and size unmodified to System.
// The counter has no destructor and uses no dynamic allocation.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: the caller's nonzero layout is passed through unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        // SAFETY: System zeroes the same requested allocation.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        // SAFETY: all allocations use System and the caller supplies their
        // original layout.
        unsafe { System.dealloc(p, layout) }
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, bytes: usize) -> *mut u8 {
        count(bytes);
        // SAFETY: p belongs to System. Both the old layout and requested size are
        // forwarded unchanged.
        unsafe { System.realloc(p, layout, bytes) }
    }
}
#[global_allocator]
static ALLOC: Counted = Counted;
fn checksum(it: impl Iterator<Item = u64>) -> u64 {
    it.fold(14695981039346656037, |h, b| {
        (h ^ b).wrapping_mul(1099511628211)
    })
}
fn readings(db: f64) -> Json {
    json!({"denon":{"on":true,"input":"BD","db":db,"muted":false}})
}

// Check the bytes sent to the browser before normalizing the build label
// for comparison across builds. All decoding happens outside the timer.
fn preview_result(body: PreviewBody, label: &str) -> Json {
    let mut result: Json = serde_json::from_slice(body.as_bytes()).unwrap();
    assert_eq!(serde_json::to_vec(&result).unwrap(), body.as_bytes());
    let mut stamps = 0;
    for cmd in result["Network"][0].as_array_mut().unwrap() {
        if cmd[0] == "text" && cmd[4] == label {
            cmd[4] = "Build 2026-12-27  |  Git unavailable".into();
            stamps += 1;
        }
    }
    assert_eq!(stamps, 1);
    result
}

fn compare_frame(frame: &[u8], previous: &[u8]) -> (usize, u64) {
    let (pixels, tail) = frame.as_chunks::<2>();
    assert!(tail.is_empty());
    assert_eq!(frame.len(), previous.len());
    let (previous, _) = previous.as_chunks::<2>();
    let changed = pixels.iter().zip(previous).filter(|(a, b)| a != b).count();
    let hash = checksum(pixels.iter().map(|&p| u64::from(u16::from_le_bytes(p))));
    (changed, hash)
}

enum Response {
    Live(Json),
    Preview(PreviewBody),
}

struct Replay<'a> {
    widget: Widget,
    surface: Screen<'a>,
    dial: Dial,
    installed: Installed,
    pressed: Origin,
    rows: Vec<Json>,
    tick: u64,
    writes: u32,
    local: bool,
    trace: bool,
}
impl<'a> Replay<'a> {
    fn new(runtime: &'a Runtime, trace: bool, local: bool) -> Self {
        let surface = Screen::panel(runtime, 32);
        let mut dial = Dial::new(
            Some(Box::new(|role| {
                let mut h = sample(role, "up", "up")?;
                h.profile.buttons[0].label = "Up".into();
                Some(h)
            })),
            None,
        );
        let mut widget = surface.widget(Area::FULL);
        widget.custom_image(|canvas, p, width| {
            let scale = width as f32 / 100.;
            canvas.rect(
                Area::rect(p.x, p.y, (100. * scale) as i32, (180. * scale) as i32),
                5,
                0x293744,
                None,
            );
        });
        let mut wheel = (*factory().wheel).clone();
        wheel["volume_ceiling_db"] = (-30).into();
        wheel["pages"]["home"]["full_remote"] = json!({"action":"handset.open","role":"tv"});
        let setup = json!({"wheel":wheel,"readings":readings(-40.)});
        let mut boot = Turn::new(&setup);
        let mut header = Publication::default();
        boot.run(&mut dial, &mut widget, local.then_some(&mut header));
        surface.refresh();
        Self {
            widget,
            surface,
            dial,
            installed: boot.installed.unwrap(),
            pressed: Origin::default(),
            rows: Vec::new(),
            tick: 0,
            writes: 0,
            local,
            trace,
        }
    }
    fn deliver(&mut self, turn: &mut Turn<'_>, delivery: Outcome) {
        if delivery == Outcome::None {
            return;
        }
        let received = &mut turn.facts.received;
        if self.pressed.label.is_empty() {
            received.level = delivery;
        } else {
            received.key = Some((self.pressed.notice, delivery));
            received.handset_key = std::mem::take(&mut self.pressed);
            received.handset = format!("API {}", delivery.name());
        }
    }

    fn apply(&mut self, name: &str, mut input: Json, delivery: Outcome) -> Json {
        self.tick += 100;
        input["now"] = self.tick.into();
        let preview = input.get("draft").and_then(Json::as_str);
        let mut turn = Turn::new(&input);
        self.deliver(&mut turn, delivery);
        let previous = self.surface.pixels().to_vec();
        self.surface.reset(self.trace);
        let start = Instant::now();
        COUNTER.set(self.trace.then_some(Heap::default()));
        let mut header = Publication::default();
        let response = if let Some(text) = preview {
            let body = PageDraft::new(&self.dial)
                .evaluate(&self.installed, text, 0, &Metrics, || ())
                .unwrap();
            Response::Preview(body)
        } else {
            let result = turn.run(
                &mut self.dial,
                &mut self.widget,
                self.local.then_some(&mut header),
            );
            if result.contains("handset_press") && result.contains("action") {
                self.pressed = turn.pressed;
            }
            Response::Live(result)
        };
        let ready = Instant::now();
        self.surface.refresh();
        let end = Instant::now();
        let heap = COUNTER.take().unwrap_or_default();
        let result = match response {
            Response::Preview(body) => preview_result(body, self.dial.face.build_label),
            Response::Live(mut result) => {
                if self.local {
                    assert!(!result.contains("page"));
                    header.write(&mut result, false);
                }
                result
            }
        };
        let (changed, pixel_hash) = compare_frame(&self.surface.pixels(), &previous);
        let event = self.surface.stats();
        assert!(changed == 0 || event.bands > 0);
        assert!(!result.is_null());
        if self.local {
            assert_eq!(self.dial.presenter.usage().viewers, 0);
            assert!(!result.contains("commands"));
        }
        let effect = if result.contains("action") {
            self.writes += 1;
            result["action"]["key"].as_str().unwrap()
        } else {
            ""
        };
        let us =
            |at: Option<Instant>| at.map_or(0., |v| v.duration_since(start).as_secs_f64() * 1e6);
        let reply = serde_json::to_vec(&result).unwrap();
        // The reference trace hashes signed char bytes, including UTF-8.
        let reply_hash = checksum(reply.into_iter().map(|b| b as i8 as u64));
        self.rows.push(json!({
            "case": name,
            "tick": self.tick,
            "page": result["page"].as_str().unwrap_or("preview"),
            "effect": effect,
            "reply": reply_hash,
            "pixels": pixel_hash,
            "changed": changed,
            "bands": event.bands,
            "submitted": event.submitted,
            "invalidated": event.invalidated,
            "new_calls": heap.calls,
            "new_bytes": heap.bytes,
            "owner_us": us(Some(ready)),
            "first_us": us(event.first),
            "last_us": us(event.last),
            "total_us": us(Some(end))
        }));
        result
    }
    fn run(mut self) -> Vec<Json> {
        use Outcome::{None, Sent, Uncertain};
        let home = json!({"readings":readings(-40.)});
        let approved = json!({"readings":readings(-41.5)});
        self.apply("unchanged", home.clone(), None);
        assert_eq!(self.surface.stats().bands, 0);
        self.apply("level", json!({"readings":readings(-40.5)}), None);
        self.apply("home", home, None);
        assert_eq!(
            self.apply("three detents", json!({"gesture":"turn -3"}), None)["action"]["db"],
            -41.5
        );
        self.tick += 300;
        self.apply("late response", approved.clone(), Sent);
        self.apply("lost", json!({"gesture":"turn 1"}), None);
        self.apply("uncertain", approved.clone(), Uncertain);
        self.apply("no retry", approved, None);
        assert_eq!(self.writes, 2);
        self.apply("settings", json!({"page":"settings"}), None);
        self.apply("scroll", json!({"gesture":"touch 233 270 233 190"}), None);
        self.apply("reverse", json!({"gesture":"touch 233 190 233 270"}), None);
        self.apply("return", json!({"page":"home"}), None);
        let tap = json!({"gesture":"touch 307 75 307 75"});
        assert_eq!(
            self.apply("first open", tap.clone(), None)["page"],
            "handset"
        );
        let key =
            json!({"gesture":"touch 233 233 233 233","panel_role":"tv","api_keys":{"tv":["up"]}});
        assert_eq!(self.apply("first key", key, None)["action"]["key"], "up");
        self.apply("feedback", json!({}), Sent);
        self.apply("back", json!({"gesture":"touch 137 77 137 77"}), None);
        assert_eq!(self.apply("repeat open", tap, None)["page"], "handset");
        self.apply("return home", json!({"page":"home"}), None);
        self.apply(
            "editor",
            json!({"draft":self.installed.wheel["pages"].to_string()}),
            None,
        );
        assert_eq!(self.writes, 3);
        assert_eq!(self.surface.stats().bands, 0);
        if self.local {
            let (first, original, serial) = {
                let p = &mut self.dial.presenter;
                p.prepare_viewer(&Metrics);
                let first = p.capture_viewer().unwrap();
                let original = frame_commands(&first);
                let serial = p.serial();
                p.prepare_viewer(&Metrics);
                assert_eq!(p.usage().viewers, 1);
                assert_eq!(original, commands(p).unwrap());
                (first, original, serial)
            };
            let data = json!({"now":self.tick+1,"page":"settings"});
            Turn::new(&data).run(
                &mut self.dial,
                &mut self.widget,
                Some(&mut Publication::default()),
            );
            let p = &mut self.dial.presenter;
            assert_ne!(serial, p.serial());
            p.prepare_viewer(&Metrics);
            assert_ne!(original, commands(p).unwrap());
            assert_eq!(original, frame_commands(&first));
            assert_eq!(p.usage().viewers, 2);
        }
        self.rows
    }
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let local = args == ["--local"];
    assert!(local || args.is_empty(), "expected --local");
    let mut power = Power::default();
    let settings = Settings::default();
    power.update(settings.dark_after, false, &settings);
    assert_eq!(power.screen, model::Screen::Dark);
    assert!(!power.accept(settings.dark_after + 20, Key::Wake, false));
    assert_eq!(power.screen, model::Screen::Awake);
    let runtime = Runtime::init();
    let mut samples = Vec::new();
    let mut plain = Vec::new();
    let mut expected = None;
    for i in -1..11 {
        for pass in 0..2 {
            let trace = (i + pass) % 2 != 0;
            let rows = Replay::new(&runtime, trace, local).run();
            let mut signature = rows.clone();
            for row in &mut signature {
                for key in [
                    "new_calls",
                    "new_bytes",
                    "owner_us",
                    "first_us",
                    "last_us",
                    "total_us",
                ] {
                    row.as_object_mut().unwrap().remove(key);
                }
            }
            assert_eq!(
                &signature,
                expected.get_or_insert_with(|| signature.clone()),
                "replay changed"
            );
            if i < 0 {
                continue;
            }
            if trace {
                samples.push(rows);
            } else {
                plain.push(
                    rows.iter()
                        .map(|v| v["total_us"].as_f64().unwrap())
                        .sum::<f64>(),
                );
            }
        }
    }
    println!(
        "{}",
        json!({"local":local,"screen":DIAMETER,"lines":32,"samples":samples,"plain_us":plain})
    );
}

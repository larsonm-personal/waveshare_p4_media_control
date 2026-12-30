//! Six warm, offline workloads. Timing includes publication and the real
//! browser decoder. Keep file reads, printing and image copies outside it.
use denon_client::{Power, Reading, Zone};
use json_values::{Json, json};

use puck_config::files::factory;
use puck_controller::live::{Dial, Effects, Order, Outcome, Volume, volume::Update};
use puck_controller::replay::Turn;
use puck_panel::Area;
use puck_panel::lvgl::{Runtime, Screen, Widget};
use puck_policy::{dial::Controls, level::Input};
use puck_room::Log;
use std::{
    collections::BTreeMap,
    hint::black_box,
    sync::Arc,
    time::{Duration, Instant},
};
type Samples = BTreeMap<String, Vec<f64>>;

fn sample(times: &mut Samples, name: &str, elapsed: Duration, count: u64) {
    times
        .entry(name.to_owned())
        .or_default()
        .push(elapsed.as_secs_f64() * 1e6 / count as f64);
}

fn level(times: &mut Samples) {
    const COUNT: u64 = 4000;
    let before = Reading {
        zone: Zone {
            power: Power::On,
            input: "BD".into(),
            db: Some(-40.),
            muted: Some(false),
            mode: "Stereo".into(),
        },
        signal: None,
    };
    let mut after = before.clone();
    after.zone.db = Some(-40.5);
    let before = Arc::new(before);
    let after = Arc::new(after);
    let turn = Input::Turn(-1);
    let mut volume = Volume::default();
    let mut controls = Controls::default();
    let mut log = Log::default();
    let start = Instant::now();
    for i in 0..COUNT {
        let mut request = Effects::default();
        let mut reply = Effects::default();
        let now = 1000 + i * 100;
        volume.handle(
            Update {
                completion: Outcome::None,
                receiver: Some(&before),
                ceiling: Some(-30.),
                now,
                input: Ok(Some(turn)),
            },
            &mut request,
            &mut log,
            &mut controls,
        );
        assert!(matches!(
            request.action,
            Some(Order::Volume {
                db: -40.5,
                ceiling: -30.0
            })
        ));
        volume.handle(
            Update {
                completion: Outcome::Sent,
                receiver: Some(&after),
                ceiling: Some(-30.),
                now: now + 50,
                input: Ok(None),
            },
            &mut reply,
            &mut log,
            &mut controls,
        );
        assert!(reply.empty(), "Readback failed");
    }
    sample(times, "level_roundtrip", start.elapsed(), COUNT);
}

struct Panel<'a> {
    widget: Widget,
    dial: Dial,
    screen: Screen<'a>,
}
impl<'a> Panel<'a> {
    fn new(runtime: &'a Runtime) -> Self {
        let screen = Screen::panel(runtime, 466);
        let dial = Dial::new(None, None);
        let widget = screen.widget(Area::FULL);
        let mut panel = Self {
            widget,
            dial,
            screen,
        };
        panel.apply(&json!({"wheel":*factory().wheel}));
        panel
    }
    fn run(&mut self, turn: &mut Turn<'_>) {
        black_box(turn.run(&mut self.dial, &mut self.widget, None));
    }
    fn apply(&mut self, input: &Json) {
        self.run(&mut Turn::new(input));
        self.screen.refresh();
    }
    fn alternating(&mut self, times: &mut Samples, name: &str, a: &Json, b: &Json, paint: bool) {
        const COUNT: u64 = 100;
        let mut turns = [Turn::new(a), Turn::new(b)];
        let before = self.screen.pixels().to_vec();
        self.run(&mut turns[0]);
        self.screen.refresh();
        assert_eq!(
            *self.screen.pixels() != before,
            paint,
            "unexpected pixel change for {name}"
        );
        self.run(&mut turns[1]);
        self.screen.refresh();
        assert!(
            *self.screen.pixels() == before,
            "{name} did not return to the initial frame"
        );

        self.screen.capture(false);
        self.screen.reset(false);
        let mut exchange = Duration::ZERO;
        let mut render = Duration::ZERO;
        for i in 0..COUNT {
            let start = Instant::now();
            self.run(&mut turns[(i % 2) as usize]);
            let changed = Instant::now();
            self.screen.refresh();
            let done = Instant::now();
            exchange += changed - start;
            render += done - changed;
        }
        self.screen.capture(true);
        assert_eq!(
            self.screen.stats().bands as u64,
            if paint { COUNT } else { 0 },
            "flushes for {name}"
        );
        sample(times, &format!("{name}_exchange"), exchange, COUNT);
        if paint {
            sample(times, &format!("{name}_render"), render, COUNT);
        }
    }
    fn display(&mut self, times: &mut Samples) {
        let reading =
            |db: f64| json!({"readings":{"denon":{"on":true,"input":"BD","db":db,"muted":false}}});
        let home = reading(-40.);
        let lower = reading(-40.5);
        let down = json!({"gesture":"touch 233 270 233 190"});
        let up = json!({"gesture":"touch 233 190 233 270"});
        let mut first = home.clone();
        first["page"] = json!("home");
        self.apply(&first);
        self.alternating(times, "idle", &home, &home, false);
        self.alternating(times, "home", &lower, &home, true);
        self.apply(&json!({"page":"settings"}));
        self.alternating(times, "settings", &down, &up, true);
    }
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("Use a Release build for benchmarks.");
        std::process::exit(1);
    }
    let runtime = Runtime::init();
    let mut panel = Panel::new(&runtime);
    let mut samples = Samples::new();
    for batch in 0..10 {
        level(&mut samples);
        panel.display(&mut samples);
        if batch == 0 {
            samples.clear();
        }
    }
    println!("{}", serde_json::to_string(&samples).unwrap());
}

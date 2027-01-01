//! The public controller accepts observations and records one write at a time.
//! There is no display, network, simulated wall clock or automatic feedback.
use avr_control::owned::{Reading, Signal, Zone};
use avr_control::{Command as Avr, Compression};
use puck_config::{
    CodecRule, Config, SceneTarget,
    files::factory,
    roles::{Switch, Target},
};
use puck_dial::model::Scene;
use puck_policy::scene::MAX_AGE;
use puck_room::{Command, Host, Log, Manual, Phase, Power, preview};

#[path = "scene/inspection.rs"]
mod inspection;

fn config() -> Config {
    let mut cfg = (*factory().model).clone();
    cfg.plan = Default::default();
    for id in ["left", "right"] {
        cfg.plan.roles.switches.push(Switch {
            id: id.into(),
            label: id.into(),
            guarded: false,
        });
    }
    cfg.targets.clear();
    cfg.linked_tv = false;
    cfg.timeout = 250;
    cfg.max_attempts = 2;
    cfg
}

fn receiver() -> Reading {
    Reading {
        zone: Zone {
            power: avr_control::Power::On,
            input: "Media Player".into(),
            db: Some(-45.0),
            muted: Some(false),
            mode: "Auto".into(),
        },
        signal: Some(Signal {
            codec: "Dolby Digital".into(),
            loudness: Some(true),
            compression: Some(Compression::Off),
            ..Signal::default()
        }),
    }
}

fn route(id: &str, input: &str, playback: Scene) -> SceneTarget {
    SceneTarget {
        id: id.into(),
        label: id.into(),
        receiver: Power::On,
        tv: Power::On,
        input: input.into(),
        playback,
        ..SceneTarget::default()
    }
}

fn quiet() -> Target {
    Target {
        slot: 1,
        required: true,
        on: false,
        ..Target::default()
    }
}

#[derive(Debug, PartialEq)]
enum Write {
    Input(String),
    Compression(Compression),
    Outlet(u8),
}
use Write::{Compression as Set, Input, Outlet};

struct Room {
    run: Host,
    avr: Reading,
    input: &'static str,
    right: Power,
    outstanding: Command,
    writes: Vec<Write>,
}

impl Room {
    fn new(cfg: Config) -> Self {
        Self {
            run: Host::new(cfg.into(), false),
            avr: receiver(),
            input: "Media Player",
            right: Power::On,
            outstanding: Command::default(),
            writes: Vec::new(),
        }
    }

    fn sample(&mut self, now: u64) {
        self.read(now, now, Some(now));
    }

    // Reads are dated when the request started, even when the answer came
    // back later. A response to a pre-write request cannot confirm a goal.
    fn read(&mut self, now: u64, started: u64, codec: Option<u64>) {
        let h = &mut self.run;
        h.seen.receiver.record(Power::On, started, now);
        h.seen.tv.record(Power::On, started, now);
        h.seen.input.record(self.input.into(), started, now);
        h.seen.switches.resize(2, Default::default());
        h.seen.switches[0].record(Power::Off, now, now);
        h.seen.switches[1].record(self.right, started, now);
        if let (Some(stamp), Some(signal)) = (codec, &self.avr.signal) {
            h.seen.codec.record(signal.codec.clone(), stamp, now);
        }
        let setting = h.advance(&self.avr.view(), self.outstanding, false, now, None);
        let step = h.status();
        if step.phase == Phase::Send {
            assert_eq!(self.outstanding, Command::None, "overlapping writes");
            let write = match (step.command, setting) {
                (Command::SelectInput, None) => Input(h.target.input.clone()),
                (Command::Audio(_), Some(Avr::Compression(level))) => Set(level),
                (Command::Outlet(target), None) => Outlet(target.slot),
                _ => panic!("unexpected write {step:?}"),
            };
            self.writes.push(write);
            self.outstanding = step.command;
            h.dispatched(now, "test");
        }
        h.routed = h.route(now);
    }

    fn complete(&mut self) {
        self.outstanding = Command::default();
    }

    fn switch_to(&mut self, input: &'static str) {
        self.avr.zone.input = input.into();
        self.input = input;
    }
}

#[test]
fn scene_replacement_waits_for_the_accepted_write_and_follows_handheld_changes() {
    let shield = route("shield", "Media Player", Scene::Shield);
    let roku = route("roku", "CBL/SAT", Scene::Roku);
    let disc = route("disc", "Blu-ray", Scene::Disc);
    let mut cfg = config();
    cfg.targets = vec![shield.clone(), roku.clone(), disc];
    let mut room = Room::new(cfg);
    assert!(room.run.select(&shield, 0, 1));
    room.sample(0);
    assert!(!room.run.pending() && room.writes.is_empty());

    assert!(room.run.select(&roku, 1, 2));
    room.sample(1);
    assert!(room.run.select(&shield, 2, 1));
    room.sample(2);
    assert_eq!(room.run.status().phase, Phase::Finishing);
    room.switch_to("CBL/SAT");
    room.complete();
    room.sample(751);
    room.switch_to("Media Player");
    room.complete();
    room.sample(876);
    assert_eq!(room.run.status().phase, Phase::Ready);
    assert_eq!(
        room.writes,
        [Input("CBL/SAT".into()), Input("Media Player".into())]
    );

    room.switch_to("CBL/SAT");
    room.sample(900);
    assert_eq!(room.run.routed, Scene::Roku);
    assert!(room.run.navigation(900).is_none());
    room.run.roku_ir = true;
    assert_eq!(room.run.navigation(900), Some(("roku", "IR")));
    room.switch_to("Blu-ray");
    room.sample(901);
    assert_eq!(room.run.routed, Scene::Disc);
    assert!(room.run.navigation(901).is_none());
}

#[test]
fn a_fresh_read_of_the_correct_outlet_is_required() {
    let mut scene = SceneTarget {
        id: "quiet".into(),
        ..SceneTarget::default()
    };
    scene.switches.before.push(quiet());
    let mut room = Room::new(config());
    assert!(room.run.select(&scene, 10, 1));
    room.read(10, 0, None);
    room.complete();
    room.read(20, 0, None);
    assert!(room.run.pending());
    room.right = Power::Off;
    room.read(30, 9, None);
    assert!(room.run.pending());
    room.sample(40);
    assert_eq!(room.run.status().phase, Phase::Ready);
    assert_eq!(room.writes, [Outlet(1)]);
}

#[test]
fn a_lost_reply_needs_fresh_feedback_from_the_correct_input() {
    let mut night = route("night", "Media Player", Scene::Shield);
    night.audio.compression = Some(Compression::High);
    let mut cinema = night.clone();
    cinema.id = "cinema".into();
    cinema.audio.compression = Some(Compression::Off);
    let mut room = Room::new(config());
    room.sample(0);
    let matches = |target: &SceneTarget, now| {
        preview(&room.run.cfg, target, &room.run.seen, &room.avr, now)
            .last()
            .unwrap()
            .matches
    };
    assert_eq!(matches(&cinema, 0), Some(true));
    assert_eq!(matches(&night, 0), Some(false));
    assert_eq!(matches(&night, MAX_AGE), None);
    assert!(room.run.select(&cinema, 10, 1));
    room.read(10, 0, None);
    assert!(!room.run.pending() && room.writes.is_empty());
    assert!(room.run.select(&night, 20, 2));
    room.read(20, 0, None);
    assert_eq!(room.writes, [Set(Compression::High)]);

    room.complete();
    room.avr.signal.as_mut().unwrap().compression = Some(Compression::High);
    room.read(30, 18, None);
    assert!(room.run.pending());
    let signal = room.avr.signal.take();
    room.sample(40);
    assert!(room.run.pending());
    room.avr.signal = signal;
    room.avr.zone.input = "Blu-ray".into();
    room.sample(50);
    assert!(room.run.pending());
    room.avr.zone.input = "Media Player".into();
    room.sample(60);
    assert_eq!(room.run.status().phase, Phase::Ready);

    let disc = route("disc", "Blu-ray", Scene::Disc);
    assert!(room.run.select(&disc, 100, 3));
    room.read(100, 60, None);
    room.complete();
    room.input = "Blu-ray";
    room.read(350, 90, None);
    assert!(room.run.pending());
    room.sample(370);
    assert_eq!(room.run.status().phase, Phase::Ready);
    assert_eq!(
        room.writes,
        [Set(Compression::High), Input("Blu-ray".into())]
    );
}

fn movie() -> SceneTarget {
    let mut scene = route("movie", "Media Player", Scene::Shield);
    scene.codec = Some(CodecRule {
        equals: "Dolby Digital".into(),
        then_level: Some(Compression::High),
        else_level: Some(Compression::Low),
        skip: true,
    });
    scene
}

#[test]
fn audio_rule_waits_for_new_diagnostics_and_accepts_a_sample_on_the_deadline() {
    let mut room = Room::new(config());
    let mut scene = movie();
    room.switch_to("Blu-ray");
    room.sample(0);
    assert!(room.run.select(&scene, 100, 1));
    room.read(100, 100, Some(0));
    assert_eq!(room.writes, [Input("Media Player".into())]);
    assert!(room.run.branch.is_empty());
    room.complete();
    room.switch_to("Media Player");
    room.read(150, 150, Some(110));
    assert!(room.run.pending() && room.run.branch.is_empty());
    room.avr.signal.as_mut().unwrap().codec = "DTS-HD MA".into();
    room.sample(400);
    assert_eq!(room.writes.last(), Some(&Set(Compression::Low)));
    assert!(room.run.branch.contains("else"));
    room.complete();
    room.avr.signal.as_mut().unwrap().compression = Some(Compression::Low);
    room.read(450, 450, Some(400));
    assert!(!room.run.pending());

    assert!(room.run.select(&scene, 500, 1));
    for now in [500, 749] {
        room.read(now, now, Some(400));
    }
    assert!(room.run.pending() && room.run.branch.is_empty());
    room.read(750, 750, Some(400));
    assert_eq!(room.run.status().phase, Phase::Ready);
    assert!(room.run.branch.contains("skip"));
    scene.codec.as_mut().unwrap().skip = false;
    room.avr.signal = None;
    assert!(room.run.select(&scene, 800, 1));
    room.sample(800);
    room.sample(1050);
    assert_eq!(room.run.status().phase, Phase::Failed);
    assert!(room.run.branch.contains("fail"));
    assert_eq!(room.writes.len(), 2);
}

#[test]
fn retries_keep_the_original_branch_but_reselection_can_choose_again() {
    let mut room = Room::new(config());
    let scene = movie();
    assert!(room.run.select(&scene, 0, 1));
    room.sample(0);
    room.avr.signal.as_mut().unwrap().codec = "DTS-HD MA".into();
    for at in [250, 500] {
        room.complete();
        room.sample(at);
    }
    assert_eq!(room.run.status().phase, Phase::Failed);
    assert_eq!(
        room.writes,
        [Set(Compression::High), Set(Compression::High)]
    );
    assert_eq!(
        room.run
            .log
            .lines
            .iter()
            .filter(|(_, s)| s.contains("then ->"))
            .count(),
        1
    );
    assert!(room.run.select(&scene, 600, 1));
    room.sample(600);
    assert_eq!(room.writes.last(), Some(&Set(Compression::Low)));
    let other = route("music", "Media Player", Scene::Shield);
    assert!(room.run.select(&other, 610, 2));
    room.complete();
    room.sample(610);
    room.sample(900);
    assert_eq!(room.writes.len(), 3);
    assert!(room.run.branch.is_empty() && !room.run.pending());
}

#[test]
fn audio_cannot_bypass_a_required_outlet() {
    let mut room = Room::new(config());
    let mut scene = movie();
    scene.switches.after_route.push(quiet());
    assert!(room.run.select(&scene, 1000, 1));
    for at in [1000, 1250, 1500] {
        room.complete();
        room.sample(at);
    }
    assert_eq!(room.run.status().phase, Phase::Failed);
    assert!(room.run.branch.is_empty());
    assert_eq!(room.writes, [Outlet(1), Outlet(1)]);
}

#[test]
fn manual_compression_confirms_lost_replies_and_bounds_retries() {
    let mut cfg = config();
    cfg.timeout = 2000;
    let mut control = Manual::new(cfg.into()).compression;
    let mut log = Log::default();
    let mut avr = receiver();
    assert!(control.request(Compression::Medium, &avr, 0, &mut log));
    assert_eq!(
        control.poll(Some(&avr), 0, &mut log, true),
        (Some(Compression::Medium), false)
    );
    control.sent(0, &mut log, "Denon HTTP", true);
    avr.signal.as_mut().unwrap().compression = Some(Compression::Medium);
    assert_eq!(control.poll(Some(&avr), 2000, &mut log, true), (None, true));
    assert!(!control.pending());

    assert!(control.request(Compression::Off, &avr, 2100, &mut log));
    assert_eq!(
        control.poll(Some(&avr), 2100, &mut log, true).0,
        Some(Compression::Off)
    );
    assert!(!control.request(Compression::Off, &avr, 2200, &mut log));
    assert_eq!(control.poll(Some(&avr), 4099, &mut log, true).0, None);
    assert_eq!(
        control.poll(Some(&avr), 4100, &mut log, true).0,
        Some(Compression::Off)
    );
    assert_eq!(
        control.poll(Some(&avr), 6100, &mut log, true),
        (None, false)
    );
    assert!(!control.pending());
}

#[test]
fn manual_outlet_waits_for_a_read_and_rejects_invalid_replacements() {
    let mut manual = Manual::new(config().into()).accessories;
    let mut log = Log::default();
    let mut state = puck_room::State::default();
    state.switches.resize_with(2, Default::default);
    let idle = Command::default();

    assert!(manual.press("right", true, 1, 10));
    assert!(!manual.press("right", true, 1, 11));
    assert!(!manual.press("left", false, 1, 12));
    assert!(!manual.press("missing", false, 9, 13));
    assert_eq!(manual.role(), "right");
    assert_eq!(
        manual.poll(&state, 14, idle, &mut log).phase,
        Phase::Missing
    );
    state.switches[1].record(Power::Off, 15, 15);
    let first = manual.poll(&state, 15, idle, &mut log);
    assert_eq!(
        (
            first.phase,
            first.command.outlet().unwrap().slot,
            first.command.power()
        ),
        (Phase::Send, 1, Power::On)
    );
    manual.sent(15, &mut log, "test", false);
    assert_eq!(
        manual.poll(&state, 16, idle, &mut log).phase,
        Phase::Confirming
    );
    assert!(!manual.matches(&state, 16));
    assert_eq!(
        manual.poll(&state, 265, idle, &mut log).phase,
        Phase::Missing
    );
    state.switches[1].record(Power::Off, 266, 266);
    let retry = manual.poll(&state, 266, idle, &mut log);
    assert_eq!((retry.phase, retry.attempt), (Phase::Send, 2));
    manual.sent(266, &mut log, "test", true);
    state.switches[1].record(Power::On, 267, 267);
    assert!(manual.matches(&state, 267));
    assert_eq!(manual.poll(&state, 267, idle, &mut log).phase, Phase::Ready);
    assert_eq!(log.lines.back().unwrap().1, "HA right on confirmed");
    assert!(!manual.pending());
}

#[test]
fn manual_outlet_replacement_observes_the_previous_write_before_submitting() {
    let mut manual = Manual::new(config().into()).accessories;
    let mut log = Log::default();
    let mut state = puck_room::State::default();
    state.switches.resize_with(2, Default::default);
    for sample in &mut state.switches {
        sample.record(Power::Off, 1, 1);
    }
    let idle = Command::default();
    assert!(manual.press("left", true, 0, 1));
    let first = manual.poll(&state, 1, idle, &mut log);
    assert_eq!(first.phase, Phase::Send);
    manual.sent(1, &mut log, "test", false);
    assert!(manual.press("right", true, 1, 2));
    let pending = manual.poll(&state, 2, first.command, &mut log);
    assert_eq!(pending.phase, Phase::Finishing);
    let next = manual.poll(&state, 3, idle, &mut log);
    assert_eq!(
        (
            next.phase,
            next.command.outlet().unwrap().slot,
            next.attempt
        ),
        (Phase::Send, 1, 1)
    );
    manual.cancel(4, &mut log, "Scene selected");
    assert_eq!(manual.role(), "");
    assert!(manual.press("right", false, 1, 5));
    assert_eq!(manual.poll(&state, 5, idle, &mut log).phase, Phase::Ready);
    assert_eq!(log.lines.back().unwrap().1, "HA right off already set");
}

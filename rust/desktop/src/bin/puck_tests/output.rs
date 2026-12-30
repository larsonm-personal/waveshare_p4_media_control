use super::*;
use denon_client::{Power as DevicePower, SendResult, Zone};
use puck_config::files::factory;
use puck_desktop::device::denon::Model;
use puck_monitor::step::{Reply, Step};
use puck_room::{Log, Phase, Power};
use puck_sim::{Equipment, Fault, Options, TvLink, switch_trial};
fn count(log: &Log, needle: &str) -> usize {
    log.lines
        .iter()
        .filter(|(at, s)| format!("[{at} ms] SIM  {s}").contains(needle))
        .count()
}
fn room_output() {
    let mut cfg = (*factory().model).clone();
    cfg.timeout = 500;
    cfg.max_attempts = 3;
    let mut d = Dial::new(Arc::new(cfg.clone()), 0);
    d.run.host.log.lines.clear();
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
        count(
            &d.run.host.log,
            "[80 ms] SIM  Sent Denon volume +0.5 dB to -31.5 dB via room model"
        ),
        1
    );
    d.apply_test(Fault::Stuck, 81);
    d.press(Key::Off, 125);
    for now in (250..=2500).step_by(125) {
        d.tick(now);
    }
    let log = &d.run.host.log;
    for (text, n) in [
        ("Sent Plug B off", 3),
        ("500 ms timeout, 2 retries", 2),
        ("[750 ms] SIM  Write retry 1/2  Sent Plug B off", 1),
        ("[1250 ms] SIM  Write retry 2/2  Sent Plug B off", 1),
        ("Stopped. Plug B timed out on attempt 3/3", 1),
        ("Sent Denon off", 0),
    ] {
        assert_eq!(count(log, text), n, "{text} in {log:?}");
    }
    d.apply_test(Fault::Normal, 2500);
    d.run.retry(2625);
    for now in (2750..=6750).step_by(125) {
        d.tick(now);
    }
    let log = &d.run.host.log;
    assert!(count(log, "Manual retry of Off") == 1 && count(log, "Sent Plug B off") == 4);
    assert!(count(log, "Sent Denon off") == 1 && count(log, "Off ready") == 1);

    cfg.max_attempts = 2;
    let cfg = Arc::new(cfg);
    let mut lost = Dial::new(cfg.clone(), 0);
    lost.run.host.log.lines.clear();
    lost.apply_test(Fault::Offline, 0);
    lost.press(Key::Off, 125);
    for t in (250..=2000).step_by(125) {
        lost.tick(t);
    }
    let log = &lost.run.host.log;
    assert_eq!(count(log, "Waiting for Plug B reading"), 2);
    assert_eq!(count(log, "Read retry 1/1  Waiting for Plug B reading"), 1);
    assert!(count(log, "Sent Plug B") == 0 && count(log, "Stopped.") == 1);

    let phone = cfg.targets.iter().position(|t| t.id == "phone").unwrap();
    let mut frozen = Dial::create(
        cfg,
        0,
        Options {
            link: TvLink::Standby,
            ..Default::default()
        },
        None,
    );
    frozen.run.host.log.lines.clear();
    frozen.select(phone, 125);
    for t in (125..=375).step_by(125) {
        frozen.tick(t);
    }
    assert_eq!(frozen.run.host.status().phase, Phase::Lead);
    frozen.apply_test(Fault::Stale, 500);
    frozen.tick(3375);
    assert_eq!(frozen.run.host.seen.switches[1].at(3375), Power::Off);
    assert_eq!(
        frozen.snapshot(3375).note,
        "Audio off  /  1/2  /  Stale reading"
    );
    for t in (3500..=5000).step_by(125) {
        frozen.tick(t);
    }
    let log = &frozen.run.host.log;
    assert!(count(log, "(stale, no write)") == 2 && count(log, "Read retry 1/1") == 1);
    assert!(count(log, "Linked TV standby blocked") == 1 && count(log, "Sent TV off") == 0);
    assert!(count(log, "Sent Plug B off") == 1 && count(log, "Sent Denon off") == 0);
}

fn diagnostics() {
    let doc = Json::parse(include_bytes!(
        "../../../../../docs/examples/switch-scenes.proposal.json"
    ))
    .unwrap();
    let mut cfg = Config::parse(&doc).unwrap();
    cfg.initial = cfg.targets.iter().position(|t| t.id == "shield").unwrap();
    for role in &mut cfg.plan.roles.switches {
        role.id.insert_str(0, "private-");
    }
    let cfg = Arc::new(cfg);
    let original = Equipment::new(&cfg, TvLink::Independent, false, None);
    for (slot, role) in cfg.switches().iter().enumerate() {
        let lamp = role.id == "private-lamp";
        for (fault, sends, waits, writes, reads) in [
            (Fault::Normal, 1, 0, 0, 0),
            (Fault::Slow, 1, 0, 0, 0),
            (Fault::Offline, 0, 3, 0, 2),
            (Fault::Stale, 1, 2, 0, 2),
            (Fault::Stuck, 3, 0, 2, 0),
        ] {
            let mut log = Log::default();
            let mut now = 0;
            switch_trial(&cfg, original.clone(), slot, fault, &mut now, &mut log);
            let n = |s: &str| count(&log, s);
            assert!(
                n("Retry test ended") == 1
                    && n(&format!("Retry test started. {}", role.label)) == 1
            );
            assert!(n(if lamp { "[Lamp off]" } else { "[Audio off]" }) > 0);
            assert!(n("switch.") == 0 && n(&role.id) == 0);
            let failed = writes + reads == 2;
            assert_eq!(n("Skipped optional switch"), usize::from(failed && lamp));
            assert_eq!(n("Stopped."), usize::from(failed && !lamp));
            assert_eq!(n("Denon standby blocked"), usize::from(failed && !lamp));
            for key in ["Sent Denon off", "Sent TV off"] {
                assert_eq!(n(key), usize::from(!failed && !lamp));
            }
            assert_eq!(n(" ready") + n("Stopped."), 1);
            for key in ["retry 1/2", "retry 2/2"] {
                assert_eq!(n(key), usize::from(failed));
            }
            assert_eq!(n(&format!("Sent {} off", role.label)), sends);
            assert_eq!(n(&format!("Waiting for {} reading", role.label)), waits);
            assert_eq!(
                n("(stale, no write)"),
                if fault == Fault::Stale { waits } else { 0 }
            );
            assert_eq!((n("Read retry"), n("Write retry")), (reads, writes));
        }
    }
    assert!(original.fault == Fault::Normal && original.avr.zone.power == DevicePower::On);
}
fn volume() {
    let mut s = Step::live(-45., puck_config::files::factory_pages()).unwrap();
    let mut z = Zone {
        power: DevicePower::On,
        input: "private-input".into(),
        db: Some(-45.),
        muted: Some(false),
        mode: "Stereo".into(),
    };
    s.record(z.clone(), 0, 1);
    s.arm(2);
    s.turn(-1, 3);
    assert!(s.dispatch(4).is_some());
    s.finish(
        Reply {
            write: Some(SendResult::Acknowledged),
            zone: Some(z.clone()),
        },
        6,
        7,
    );
    z.db = Some(-45.5);
    s.record(z.clone(), 257, 258);
    assert_eq!(count(&s.log, "Sent Denon volume"), 1);
    assert_eq!(count(&s.log, "readback retry 1/2"), 1);
    assert_eq!(count(&s.log, "confirmed -45.5 dB (255 ms from gesture)"), 1);
    assert_eq!(count(&s.log, "private-input"), 0);
    assert_eq!(count(&s.log, "from -45.0 to -45.5 dB"), 1);
    z.db = Some(-47.);
    s.record(z, 1300, 1310);
    s.refresh(1310);
    assert_eq!(
        count(&s.log, "Denon now reports -47.0 dB. Controls locked."),
        1
    );
    assert!(s.elapsed == "255 ms" && !s.can_arm);
    let mut model = Model::default();
    model.log.lines.clear();
    model.turn(1, 10);
    model.turn(1, 20);
    assert!(model.log.lines.is_empty());
    model.update(250);
    model.update(600);
    assert_eq!(count(&model.log, "Sent Denon volume +1.0 dB"), 1);
    assert_eq!(count(&model.log, "Denon confirmed"), 1);
}
pub fn check() {
    room_output();
    diagnostics();
    volume();
}

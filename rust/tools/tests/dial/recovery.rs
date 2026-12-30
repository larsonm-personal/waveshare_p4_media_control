use super::*;
use puck_sim::{Equipment, Fault, TvLink, switch_trial};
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
    use puck_room::{Command, OutletCommand, State};
    let old = cfg();
    let mut moved = old.clone();
    moved.plan.roles.switches.swap(0, 1);
    let mut changed = old.clone();
    changed.plan.roles.switches[0].id = "replacement".into();
    let request = Command::Outlet(OutletCommand::new(0, false));
    for next in [&moved, &changed] {
        let mut devices = Equipment::new(&old, TvLink::Independent, true, None);
        devices.outlets.fill(Power::On);
        devices.set_fault(Fault::Slow, 0);
        assert!(devices.submit(request, "", None, 10).is_some());
        assert!(devices.submit(request, "", None, 20).is_none());
        devices.reconfigure(&old, next);
        let mut state = State::default();
        let retained = next.switches()[1].id == old.switches()[0].id;
        assert_eq!(
            devices
                .pending()
                .and_then(Command::outlet)
                .map(|target| target.slot),
            retained.then_some(1)
        );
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
    use puck_room::{Command, OutletCommand, State};
    let mut devices = Equipment::new(&cfg(), TvLink::Independent, true, None);
    for command in [
        Command::None,
        Command::Observe(Device::Receiver),
        Command::Observe(Device::Tv),
        Command::Observe(Device::Input),
        Command::SelectInput,
        Command::Observe(Device::TvInput),
        Command::Observe(Device::Audio),
        Command::Observe(Device::Outlet),
        Command::Outlet(OutletCommand::new(u8::MAX, false)),
        Command::Audio(puck_room::AudioSetting::Compression),
    ] {
        assert!(devices.submit(command, "", None, 10).is_none());
        assert!(devices.pending().is_none());
    }
    let mismatched = devices.submit(
        Command::Audio(puck_room::AudioSetting::Compression),
        "",
        Some(avr_control::Command::SetDynamicEq(true)),
        10,
    );
    assert!(mismatched.is_none() && devices.pending().is_none());
    let request = Command::Tv { on: false };
    assert!(devices.submit(request, "", None, u64::MAX - 2).is_some());
    let mut state = State::default();
    devices.read(&mut state, u64::MAX - 1);
    assert_eq!(devices.pending(), Some(request));
    devices.read(&mut state, u64::MAX);
    assert!(devices.pending().is_none());
}

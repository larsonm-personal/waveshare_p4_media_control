use super::*;
fn start() -> Trial {
    let mut t = Trial::demo();
    let d = &mut t.dial;
    d.record(zone(-45.), 0, 1);
    d.arm(2);
    d.turn(-1, 3);
    assert!(d.dispatch(4).is_some());
    t
}
fn skipped(s: &mut Step, now: u64) {
    s.finish(
        Reply {
            write: Some(SendResult::Skipped),
            zone: None,
        },
        4,
        now,
    );
    s.refresh(now);
    assert_eq!(s.status, "No step sent");
}
fn guards() {
    for level in [-80., -41.1, 0., f64::NAN] {
        assert!(Step::live(level, puck_config::files::factory_pages()).is_none());
    }
    let z = zone(-45.);
    let mut d = Step::live(-45., puck_config::files::factory_pages()).unwrap();
    for (t, sample) in [
        (
            0,
            Zone {
                power: Power::Standby,
                ..z.clone()
            },
        ),
        (
            2,
            Zone {
                muted: Some(true),
                ..z.clone()
            },
        ),
        (
            4,
            Zone {
                muted: None,
                ..z.clone()
            },
        ),
    ] {
        d.record(sample, t, t + 1);
        d.refresh(t + 1);
        assert!(!d.can_arm);
    }
    d.record(z.clone(), 6, 7);
    d.arm(8);
    d.turn(1, 9);
    d.turn(-1, 10);
    assert!(d.dispatch(11).is_none());
    d.arm(12);
    let mut next = z.clone();
    next.input = "MPLAY".into();
    d.record(next.clone(), 13, 14);
    d.turn(-1, 15);
    assert!(d.dispatch(16).is_none());
    d.arm(17);
    d.turn(-1, 18);
    next.db = Some(-47.);
    d.record(next, 18, 19);
    assert!(d.dispatch(20).is_none());
    d.refresh(20);
    assert!(!d.can_arm);
    d.record(z.clone(), 30, 31);
    d.arm(32);
    d.turn(-1, 3030);
    assert!(d.dispatch(3031).is_none());
    d.record(z.clone(), 4000, 4001);
    d.arm(4002);
    for t in (5000..=14000).step_by(1000) {
        d.record(z.clone(), t, t + 1);
    }
    d.turn(-1, 14002);
    assert!(d.dispatch(14003).is_none());

    let mut lost = Step::live(-45., puck_config::files::factory_pages()).unwrap();
    lost.record(z.clone(), 0, 1);
    lost.arm(2);
    lost.turn(-1, 3);
    lost.finish(
        Reply {
            zone: None,
            write: None,
        },
        2,
        4,
    );
    lost.record(z, 5100, 5120);
    lost.turn(-1, 5121);
    assert!(lost.dispatch(5122).is_none());
    lost.refresh(5122);
    assert!(lost.can_arm);
}
fn cancel_while_checking() {
    let mut trial = start();
    let cancelled = trial.dial.cancellation();
    assert!(!cancelled());
    trial.dial.turn(1, 5);
    assert!(cancelled());
    // A request already sent can still have a valid readback. Reversing
    // the dial must never claim that such a step was cancelled.
    trial.dial.finish(
        Reply {
            zone: Some(zone(-45.5)),
            write: Some(SendResult::Acknowledged),
        },
        4,
        6,
    );
    trial.dial.refresh(6);
    assert_eq!(trial.dial.status, "Step confirmed");
    assert!(trial.dial.dispatch(7).is_none());

    let closing = start();
    let cancelled = closing.dial.cancellation();
    drop(closing);
    assert!(cancelled());
}

fn late_reports(rig: &mut Rig<'_>) {
    let mut lost = start();
    lost.dial.finish(
        Reply {
            zone: None,
            write: None,
        },
        4,
        5,
    );
    lost.dial.refresh(6);
    rig.capture(&lost.snapshot(6), "denon-step-lost");
    lost.dial.record(zone(-45.), 5100, 5120);
    lost.dial.refresh(5120);
    assert!(lost.dial.status == "Not confirmed" && !lost.dial.can_arm);
    let mut fast = start();
    skipped(&mut fast.dial, 5);
    assert!(fast.dial.due(5));
    let mut slow = start();
    slow.dial.refresh(3003);
    skipped(&mut slow.dial, 3400);
    assert_eq!(slow.dial.elapsed, "3000 ms");
    let mut late = start();
    let s = &mut late.dial;
    s.record(zone(-45.5), 2900, 3004);
    s.refresh(3004);
    assert_eq!(s.status, "Not confirmed");
    s.record(zone(-45.5), 3050, 3070);
    let messages = s
        .log
        .drain()
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n");
    let update = messages
        .find("Denon now reports -45.5 dB. Controls locked.")
        .unwrap();
    assert!(messages.find("confirmation timed out").unwrap() < update);
    assert_eq!(messages.matches("Denon now reports").count(), 1);
    assert!(s.elapsed == "3001 ms" && s.dispatch(3071).is_none());
    let mut pending = start();
    for t in [10, 310, 610] {
        pending.dial.record(zone(-45.), t, t + 10);
    }
    pending.dial.refresh(620);
    assert!(pending.dial.status == "Not confirmed" && !pending.dial.due(870));
}

pub fn check(rig: &mut Rig<'_>) {
    guards();
    cancel_while_checking();
    let mut trial = Trial::demo();
    // In a real trial, arming is available only in the side panel.
    let mut live = Step::live(-45., puck_config::files::factory_pages()).unwrap();
    assert!(!live.can_arm);
    live.record(zone(-45.), 0, 10);
    live.refresh(10);
    let mut frame = Dashboard {
        face: live.face.clone(),
        can_arm: live.can_arm,
        ..Default::default()
    };
    rig.render(&frame);
    assert_eq!(rig.key(CX, CY - 177), Key::None);
    assert_eq!(rig.key(CX, CY + 177), Key::None);
    assert_eq!(rig.tap(710, 425), Tap::Tool(Tool::ArmStep));
    trial.dial.record(zone(-45.), 0, 10);
    trial.dial.refresh(10);
    rig.capture(&trial.snapshot(10), "denon-step-ready");
    assert_eq!(rig.key(CX, CY - 177), Key::ArmStep);
    live.arm(20);
    live.refresh(20);
    frame.face = live.face.clone();
    frame.can_arm = live.can_arm;
    rig.render(&frame);
    assert_eq!(rig.tap(858, 425), Tap::Tool(Tool::CancelStep));
    assert_eq!(rig.key(CX, CY + 177), Key::Quieter);
    for (x, y) in [(CX + 177, CY), (CX, CY), (CX, CY - 177)] {
        assert_eq!(rig.key(x, y), Key::None);
    }
    trial.dial.arm(20);
    trial.dial.refresh(20);
    rig.capture(&trial.snapshot(20), "denon-step-armed");
    assert_eq!(rig.key(CX, CY - 177), Key::CancelStep);
    let d = &mut trial.dial;
    d.turn(-30, 21);
    let write = d.dispatch(22).unwrap();
    assert!(write.before().db == Some(-45.) && write.deadline - 22 == 2999);
    assert_eq!(
        Command::SetVolume(write.target_db())
            .path(&mut [0; 192])
            .unwrap(),
        "/goform/formiPhoneAppVolume.xml?1+-45.5"
    );
    d.turn(-2, 23);
    assert!(d.dispatch(24).is_none());
    d.record(zone(-45.), 22, 60);
    assert!(!d.due(309) && d.due(310) && d.dispatch(310).is_none());
    d.refresh(310);
    assert_eq!(d.face.volume, "-45.0");
    d.record(zone(-45.5), 310, 350);
    d.refresh(350);
    assert!(d.status == "Step confirmed" && d.face.volume == "-45.5");
    rig.capture(&trial.snapshot(350), "denon-step-confirmed");
    assert_eq!(rig.key(CX, CY + 177), Key::None);
    let d = &mut trial.dial;
    d.record(zone(-45.), 1400, 1450);
    d.refresh(1450);
    assert!(!d.can_arm && d.face.volume == "-45.0");
    assert!(d.face.audio == "Confirmed -45.5 dB" && d.face.detail == "Level changed");
    assert_eq!(d.elapsed, "329 ms");
    late_reports(rig);
}

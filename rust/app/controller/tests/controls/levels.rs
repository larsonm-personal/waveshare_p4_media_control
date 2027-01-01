use super::*;
use puck_policy::{dial::Controls, level::Input};
use std::sync::Arc;
const CASES: &str = include_str!("../../../../../tests/migration/level.txt");

fn effect(out: &Effects, limit: Option<f64>) -> String {
    match &out.action {
        None => "-".into(),
        Some(Order::Read) => "read".into(),
        Some(Order::Volume { db, ceiling }) => {
            assert_eq!(Some(*ceiling), limit);
            format!("set:{}", room::half_db(*db).unwrap())
        }
        Some(Order::Mute { muted, ceiling }) => {
            assert_eq!(Some(*ceiling), limit);
            format!("mute:{}", u8::from(*muted))
        }
        Some(action) => panic!("unexpected {}", action.key()),
    }
}

fn reason(text: &str) -> &str {
    if text.is_empty() {
        return "-";
    }
    for (phrase, name) in [
        ("Denon confirmed", "confirmed"),
        ("Denon reply lost", "uncertain"),
        ("Denon changed or unavailable", "blocked"),
        ("Denon input changed", "source"),
        ("changed elsewhere", "external"),
        ("Denon readback retry 1", "retry1"),
        ("Denon readback retry 2", "retry2"),
        ("Denon level unchanged", "unchanged"),
        ("confirmation timed out", "expired"),
        ("Denon volume limit", "limit"),
        ("Check Denon input", "unavailable"),
        ("Set volume_ceiling_db", "limit_missing"),
    ] {
        if text.contains(phrase) {
            return name;
        }
    }
    text
}

#[test]
fn volume_and_mute_trace() {
    for origin in [0, 5_000_000_000u64] {
        let mut volume = Volume::default();
        let mut controls = Controls::default();
        let mut previous = "";
        for line in CASES
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            let &[
                name,
                time,
                event,
                steps,
                db,
                muted,
                input,
                limit,
                expected,
                why,
            ] = fields.as_slice()
            else {
                panic!("{line}")
            };
            if previous != name {
                controls = Controls::default();
                volume = Volume::default();
                previous = name;
            }
            let now = origin + time.parse::<u64>().unwrap();
            let limit = (limit != "-").then(|| limit.parse::<f64>().unwrap() / 2.);
            let seen = Arc::new(Reading {
                zone: Zone {
                    power: avr_control::Power::On,
                    input: input.into(),
                    db: Some(db.parse::<f64>().unwrap() / 2.),
                    muted: Some(muted == "1"),
                    mode: "Stereo".into(),
                },
                signal: None,
            });
            let mut gesture = None;
            let completion = match event {
                "turn" => {
                    gesture = Some(Input::Turn(steps.parse().unwrap()));
                    Outcome::None
                }
                "mute" => {
                    gesture = Some(Input::ToggleMute);
                    Outcome::None
                }
                "sent" => Outcome::Sent,
                "blocked" => Outcome::Blocked,
                "uncertain" => Outcome::Uncertain,
                "read" => Outcome::Read,
                "poll" => Outcome::None,
                _ => panic!("{line}"),
            };
            let mut log = Log::default();
            let mut out = Effects::default();
            volume.handle(
                volume::Update {
                    completion,
                    receiver: (input != "-").then_some(&seen),
                    ceiling: limit,
                    now,
                    input: Ok(gesture),
                },
                &mut out,
                &mut log,
                &mut controls,
            );
            if let Some(ref action) = out.action {
                assert_eq!(action.device(), "denon");
                let ticket = volume.session.ticket().unwrap();
                assert_ne!(ticket.operation, 0);
                assert_eq!(volume.session.operation(), ticket.operation);
                assert!(ticket.deadline > now);
            }
            assert_eq!(effect(&out, limit), expected, "{line}");
            let message = log.lines.back().map_or("", |(_, s)| s.as_str());
            assert_eq!(reason(message), why, "{line}");
            assert_eq!(
                out.stop_turns,
                !matches!(why, "-" | "confirmed" | "retry1" | "retry2"),
                "{line}"
            );
        }
    }
}

#[test]
fn a_timed_out_request_retires_a_younger_deferred_turn() {
    use puck_policy::dial::{Context, Screen};
    let mut controls = Controls::default();
    let mut volume = Volume::default();
    let mut log = Log::default();
    let shown = Arc::new(receiver());
    let ctx = Context {
        screen: Screen::default(),
        source: 1,
        limit: Some(-60),
    };
    let mut tick = |now, detents| {
        controls.turn(detents);
        let input = controls.level(ctx, now, volume.session.ticket().is_some(), false, false);
        let mut out = Effects::default();
        volume.handle(
            volume::Update {
                now,
                completion: Outcome::None,
                receiver: Some(&shown),
                ceiling: Some(-30.),
                input,
            },
            &mut out,
            &mut log,
            &mut controls,
        );
        out
    };
    assert!(tick(100, -1).action.is_some());
    assert!(tick(650, -1).action.is_none());
    assert!(tick(1300, 0).stop_turns);
    assert!(
        tick(1310, 0).action.is_none(),
        "queued detent escaped after timeout"
    );
    assert!(matches!(
        tick(1400, -1).action,
        Some(Order::Volume { db: -45.5, .. })
    ));
}

#[test]
fn delivery_uses_its_own_readback_even_when_the_next_poll_disagrees() {
    let mut controls = Controls::default();
    let mut v = Volume::default();
    let mut log = Log::default();
    let shown = Arc::new(receiver());
    let mut measured = shown.zone.clone();
    measured.db = Some(-45.5);
    for (start, source, reported) in [(100, 1, 1), (300, 10, 12)] {
        let mut request = Effects::default();
        v.supply(start - 20, start - 10, None, source);
        v.handle(
            volume::Update {
                completion: Outcome::None,
                receiver: Some(&shown),
                ceiling: Some(-30.),
                now: start,
                input: Ok(Some(Input::Turn(-1))),
            },
            &mut request,
            &mut log,
            &mut controls,
        );
        assert!(matches!(
            request.action,
            Some(Order::Volume { db: -45.5, .. })
        ));
        let operation = v.session.operation();
        assert_eq!(Arc::strong_count(&shown), 2);
        assert_ne!(operation, 0);
        assert_eq!(v.session.ticket().unwrap().source, source);
        let mut evidence = volume::Evidence {
            operation: operation + 1,
            source: reported,
            receipt: start + 30,
            started: start + 40,
            received: start + 50,
            sample: volume::sample(&measured),
        };
        let mut result = Effects::default();
        v.supply(start + 60, start + 70, Some(evidence), reported);
        v.handle(
            volume::Update {
                completion: Outcome::Sent,
                receiver: Some(&shown),
                ceiling: Some(-30.),
                now: start + 80,
                input: Ok(None),
            },
            &mut result,
            &mut log,
            &mut controls,
        );
        assert_eq!(v.session.operation(), operation);
        assert!(result.action.is_none());
        evidence.operation = operation;
        v.supply(start + 60, start + 70, Some(evidence), reported);
        v.handle(
            volume::Update {
                completion: Outcome::Sent,
                receiver: Some(&shown),
                ceiling: Some(-30.),
                now: start + 81,
                input: Ok(None),
            },
            &mut result,
            &mut log,
            &mut controls,
        );
        assert_eq!(v.session.operation(), 0);
        assert!(v.session.ticket().is_none());
        assert_eq!(Arc::strong_count(&shown), 1);
        assert_eq!(result.stop_turns, source != reported);
        assert!(result.action.is_none());
    }
}

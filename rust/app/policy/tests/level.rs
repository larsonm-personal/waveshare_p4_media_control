use puck_policy::level::*;

fn reading(half_db: i32, started: u64) -> Reading {
    Reading {
        level: Level {
            half_db,
            muted: false,
        },
        source: 1,
        started,
    }
}

fn normalize(decision: Decision) -> (String, String) {
    let (op, why) = match decision {
        Decision::None => ("-".into(), "-".into()),
        Decision::Write(Command::Volume(n)) => (format!("set:{n}"), "-".into()),
        Decision::Write(Command::Mute(m)) => (format!("mute:{}", u8::from(m)), "-".into()),
        Decision::Read(n) => ("read".into(), format!("retry{n}")),
        Decision::Confirmed => ("-".into(), "confirmed".into()),
        Decision::Stop(reason) => (
            "-".into(),
            match reason {
                Stop::LimitMissing => "limit_missing".into(),
                _ => format!("{reason:?}").to_lowercase(),
            },
        ),
    };
    (op, why)
}

#[test]
fn same_cases_as_native() {
    for origin in [0, 5_000_000_000] {
        let mut policy = Control::default();
        let mut name = "";
        for line in include_str!("../../../../tests/migration/level.txt").lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let fields: Vec<_> = line.split_whitespace().collect();
            let &[
                case,
                time,
                event,
                steps,
                db,
                mute,
                source,
                ceiling,
                effect,
                reason,
            ] = fields.as_slice()
            else {
                panic!("Invalid row {line}")
            };
            if case != name {
                name = case;
                policy = Control::default();
            }
            let now = origin + time.parse::<u64>().unwrap();
            let seen = (source != "-").then(|| Reading {
                level: Level {
                    half_db: db.parse().unwrap(),
                    muted: mute == "1",
                },
                source: if source == "BD" { 1 } else { 2 },
                started: now,
            });
            let limit = (ceiling != "-").then(|| ceiling.parse().unwrap());
            let action = match event {
                "turn" => policy.request(Input::Turn(steps.parse().unwrap()), seen, limit, now),
                "mute" => policy.request(Input::ToggleMute, seen, limit, now),
                "poll" => Decision::None,
                _ => policy.finish(
                    match event {
                        "sent" => Delivery::Sent,
                        "read" => Delivery::Read,
                        "blocked" => Delivery::Blocked,
                        "uncertain" => Delivery::Uncertain,
                        _ => panic!("Unknown event in {line}"),
                    },
                    seen,
                    limit,
                    now,
                ),
            };
            assert_eq!(normalize(action), (effect.into(), reason.into()), "{line}");
            assert_eq!(policy.waiting(), effect != "-", "{line}");
        }
    }
}

#[test]
fn older_sample_cannot_confirm_or_extend_the_deadline() {
    let mut c = Control::default();
    let limit = Some(-60);
    assert_eq!(
        c.request(Input::Turn(-1), Some(reading(-80, 99)), limit, 100),
        Decision::Write(Command::Volume(-81))
    );
    assert_eq!(
        c.request(Input::Turn(-1), Some(reading(-80, 99)), limit, 101),
        Decision::Stop(Stop::Busy)
    );
    assert_eq!(
        c.finish(Delivery::Sent, Some(reading(-81, 100)), limit, 130),
        Decision::Read(1)
    );
    assert_eq!(c.deadline(), Some(1300));
    assert_eq!(
        c.finish(Delivery::Read, Some(reading(-81, 1200)), limit, 1300),
        Decision::Stop(Stop::Expired)
    );
    assert_eq!(
        c.finish(Delivery::Read, Some(reading(-81, 1200)), limit, 1301),
        Decision::None
    );
}

#[test]
fn stale_or_reconfigured() {
    let mut c = Control::default();
    assert_eq!(
        c.request(Input::ToggleMute, Some(reading(-80, 0)), Some(-60), 3000),
        Decision::Stop(Stop::Limit)
    );
    c.request(Input::ToggleMute, Some(reading(-80, 3000)), Some(-60), 3001);
    assert_eq!(
        c.finish(Delivery::Sent, Some(reading(-80, 3005)), Some(-62), 3010),
        Decision::Stop(Stop::Source)
    );
    assert!(!c.waiting());
}

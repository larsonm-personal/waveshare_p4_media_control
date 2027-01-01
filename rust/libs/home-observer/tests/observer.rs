use home_observer::*;

#[test]
fn classify_http_without_touching_failed_bodies() {
    for (status, outcome) in [
        (302, Outcome::StopSession),
        (401, Outcome::StopSession),
        (404, Outcome::StopEntity),
        (408, Outcome::Retry),
        (429, Outcome::Retry),
        (500, Outcome::Retry),
    ] {
        let failure = decode::<Item>("player", status, || panic!()).unwrap_err();
        assert_eq!(failure.outcome(), outcome);
    }
}

#[test]
fn separate_retries_and_age_at_request_start() {
    let mut a = Schedule::default();
    let mut b = Schedule::default();
    a.record(Outcome::Ok, 100, 1300);
    assert!(a.current(12099));
    assert!(!a.current(12100));
    assert_eq!(a.next_poll(), 6300);
    b.record(Outcome::Retry, 100, 200);
    assert!(!b.retry() && b.due(2200));
    b.record(Outcome::Retry, 2200, 2300);
    assert_eq!(b.next_poll(), 6300);
    assert_eq!(
        b.record(Outcome::Retry, 6300, 6350).outcome,
        Outcome::StopEntity
    );
    assert!(!b.due(u64::MAX) && b.exhausted() && b.retry());
    assert!(b.due(6400) && !b.exhausted());
    b.record(Outcome::StopSession, 6400, 6401);
    assert!(!b.retry() && !b.due(u64::MAX));
    let late = a.record(Outcome::Ok, 13000, 25000);
    assert!(late.expired && !a.current(25000));
    assert_eq!(a.failures(), 1);
    assert_eq!(a.record(Outcome::Ok, 27100, 27200).outcome, Outcome::Ok);
    assert_eq!(a.failures(), 0);
    assert_eq!(a.sampled_at(), 27100);
}

#[derive(Clone, Copy)]
struct Item<'a> {
    name: &'a str,
    at: f64,
}
impl<'a> Object<'a> for Item<'a> {
    fn object(self, key: &str) -> Result<Option<Self>, Failure> {
        Ok((key == "attributes").then_some(self))
    }
    fn text(self, key: &str) -> Option<&'a str> {
        match key {
            "entity_id" => Some("player"),
            "state" => Some("playing"),
            "app_name" => Some(self.name),
            "media_title" => Some(""),
            "sound_mode" => Some("Auto"),
            _ => None,
        }
    }
    fn number(self, key: &str) -> Option<f64> {
        match key {
            "media_position" => Some(self.at),
            "media_duration" => Some(60.5),
            "volume_level" => Some(0.0),
            _ => None,
        }
    }
    fn boolean(self, key: &str) -> Option<bool> {
        (key == "is_volume_muted").then_some(false)
    }
}

#[test]
fn exact_identity_media_units_and_safe_text() {
    let name = format!("{}\t\u{e8}", "a".repeat(254));
    let item = Item {
        name: &name,
        at: 0.125,
    };
    assert_eq!(
        decode("other", 200, || Some(item)),
        Err(Failure::WrongEntity)
    );
    let state = decode("player", 200, || Some(item)).unwrap();
    assert_eq!(state.title.len(), 255);
    let mut bytes = state.title.as_bytes().to_vec();
    sanitize(&mut bytes);
    assert_eq!(bytes.last(), Some(&b' '));
    assert_eq!(state.sound_mode, "Auto");
    assert_eq!(state.volume, Some(0.0));
    assert_eq!(state.muted, Some(false));
    let media = state.media.unwrap();
    assert_eq!((media.position_ms, media.duration_ms), (125, 60500));
    for at in [f64::NAN, -1.0, 60.501] {
        assert!(
            decode("player", 200, || Some(Item { at, ..item }))
                .unwrap()
                .media
                .is_none()
        );
    }
}

#[test]
fn policy_time_observation_age_across_rollover() {
    // Only elapsed age uses wrapping arithmetic. Absolute poll deadlines saturate.
    for start in [0, u64::MAX - 500] {
        for age in [MAX_AGE_MS - 1, MAX_AGE_MS, MAX_AGE_MS + 1] {
            let mut schedule = Schedule::default();
            let now = start.wrapping_add(age);
            schedule.record(Outcome::Ok, start, start);
            assert_eq!(schedule.current(now), age < MAX_AGE_MS);
            let result = schedule.record(Outcome::Ok, start, now);
            assert_eq!(result.expired, age >= MAX_AGE_MS);
            let next = schedule.next_poll();
            assert_eq!(next - now, if result.expired { 2000 } else { 5000 });
            assert!(!schedule.due(next - 1));
            assert!(schedule.due(next) && schedule.due(next + 1));
        }
    }
}

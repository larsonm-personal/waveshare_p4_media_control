//! A targeted read can include older, untouched slots. Validate the same
//! evidence the scene planner and the direct controls will both consume.
use puck_config::files::factory;
use puck_controller::live::SwitchFeedback;
use puck_policy::assistant::Observation;
use puck_room::{Power, State};

#[test]
fn rebind_by_role_without_refreshing_the_sample() {
    let mut c = (*factory().model).clone();
    let mut s = State::default();
    let mut feed = SwitchFeedback::default();
    for start in [100, 3100] {
        feed.accept(
            &c,
            &mut [Observation {
                source: 2,
                started: start,
                received: start + 10,
                slot: 0,
                power: Power::On,
            }],
            2,
            start + 10,
        );
        feed.bind(&mut s, &c);
    }
    assert_eq!(s.outlet(0).at(5100), Power::On);
    c.plan.roles.switches.swap(0, 1);
    feed.bind(&mut s, &c);
    assert_eq!(s.outlet(0).at(5100), Power::Unknown);
    assert_eq!(s.outlet(1).at(5100), Power::On);
    assert_eq!(s.outlet(1).at(8100), Power::Unknown);
    feed.accept(&c, &mut [], 0, 5200);
    feed.bind(&mut s, &c);
    assert_eq!(s.outlet(1).at(5200), Power::Unknown);
}

fn reading(slot: u32, started: u64) -> Observation {
    Observation {
        slot,
        started,
        received: started + 5,
        source: 2,
        power: Power::On,
    }
}

#[test]
fn repeated_slots_keep_their_age_and_missing_slots_expire() {
    let cfg = &factory().model;
    let mut state = State::default();
    let mut feed = SwitchFeedback::default();
    feed.accept(cfg, &mut [reading(0, 10), reading(1, 15)], 2, 20);
    feed.accept(cfg, &mut [reading(0, 10), reading(1, 55)], 2, 60);
    feed.bind(&mut state, cfg);
    assert_eq!(state.outlet(0).time.started, Some(10));
    assert_eq!(state.outlet(0).since(), 20);
    assert_eq!(state.outlet(1).time.started, Some(55));
    let mut next = [reading(0, 5), reading(1, 70)];
    feed.accept(cfg, &mut next, 2, 80);
    assert_eq!(next[0].power, Power::Unknown);
    assert_eq!(next[1].power, Power::On);
    feed.bind(&mut state, cfg);
    assert_eq!(state.outlet(0).at(80), Power::Unknown);
    assert_eq!(state.outlet(1).at(80), Power::On);
    feed.accept(cfg, &mut [reading(0, 90)], 2, 95);
    feed.bind(&mut state, cfg);
    assert_eq!(state.outlet(1).at(95), Power::Unknown);
}

#[test]
fn invalid_batches_revoke_the_cached_and_returned_states() {
    let cfg = &factory().model;
    for mut batch in [
        [reading(0, 50), reading(0, 60)],
        [reading(1, 50), reading(0, 60)],
        [reading(0, 50), reading(1, 140)],
        [reading(0, 5), reading(1, 10)],
        [
            reading(0, 50),
            Observation {
                source: 1,
                ..reading(1, 60)
            },
        ],
    ] {
        let mut state = State::default();
        let mut feed = SwitchFeedback::default();
        feed.accept(cfg, &mut [reading(0, 20)], 2, 30);
        feed.accept(cfg, &mut batch, 2, 100);
        assert!(batch.iter().all(|sample| sample.power == Power::Unknown));
        feed.bind(&mut state, cfg);
        assert_eq!(state.outlet(0).at(100), Power::Unknown);
    }
}

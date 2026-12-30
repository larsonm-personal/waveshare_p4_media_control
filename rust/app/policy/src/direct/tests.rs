use super::*;

fn input(now: u64, event: Event, operation: u64) -> Input {
    Input {
        event,
        operation,
        now,
        started: now,
        source: 3,
        timeout: 100,
        limit: 2,
        sample: Sample::Different,
        available: true,
    }
}
const DRC: Event = Event::Select(Target::Compression(2));
const LAMP: Event = Event::Select(Target::Outlet { slot: 4, on: true });

#[test]
fn double_tap_and_uncertain_write_have_one_budget() {
    let mut d = Direct::default();
    let first = d.advance(input(1, DRC, 0));
    assert_eq!(first.effect, Effect::Write);
    let sent = d.advance(input(4, Event::Uncertain, first.operation));
    assert_eq!(sent.wait, Some(97));
    assert_eq!(d.advance(input(5, DRC, 0)).outcome, Outcome::Ignored);
    assert_eq!(
        d.advance(input(101, Event::Observe, 0)).effect,
        Effect::None
    );
    let second = d.advance(input(101, Event::Retry, 0));
    assert_eq!(second.attempt, 2);
    assert_ne!(second.operation, first.operation);
    assert_eq!(
        d.advance(input(102, Event::Refused, first.operation))
            .outcome,
        Outcome::Ignored
    );
    d.advance(input(103, Event::Sent, second.operation));
    let timeout = d.advance(input(201, Event::Retry, 0));
    assert_eq!(timeout.outcome, Outcome::Timeout);
    assert_eq!(timeout.notice, 2500);
    assert_eq!(timeout.operation, 0);
}

#[test]
fn only_a_new_check_can_authorize_each_outlet_write() {
    let mut d = Direct::default();
    let check = d.advance(input(1, LAMP, 0));
    assert_eq!(check.effect, Effect::Check);
    assert_eq!(
        d.advance(input(1, Event::Sent, check.operation)).outcome,
        Outcome::Ignored
    );
    let write = d.advance(input(2, Event::Checked, check.operation));
    assert_eq!(write.effect, Effect::Write);
    assert_eq!(
        d.advance(input(3, Event::Checked, check.operation)).outcome,
        Outcome::Ignored
    );
    d.advance(input(4, Event::Uncertain, write.operation));
    let retry = d.advance(input(102, Event::Retry, 0));
    assert_eq!(retry.effect, Effect::Check);
    assert_eq!(
        d.advance(Input {
            started: 101,
            ..input(103, Event::Checked, retry.operation)
        })
        .outcome,
        Outcome::Unavailable
    );
    let c = d.advance(input(104, LAMP, 0));
    assert_eq!(
        d.advance(Input {
            sample: Sample::Matches,
            ..input(105, Event::Checked, c.operation)
        })
        .outcome,
        Outcome::Already
    );
}

#[test]
fn assignment_follows_the_exact_goal_and_dispatch_phase() {
    use crate::assistant::Intent;
    let mut d = Direct::default();
    let read = d.advance(input(1, LAMP, 0)).operation;
    assert_eq!(d.assignment(read, 3, 1), Some(Intent::Check(4)));
    assert_eq!(d.assignment(read, 4, 1), None);
    let write = d.advance(input(2, Event::Checked, read)).operation;
    assert_eq!(d.assignment(read, 3, 2), None);
    assert_eq!(d.assignment(write, 3, 2), Some(Intent::Set(4, true)));
    d.advance(input(3, Event::Uncertain, write));
    assert_eq!(d.assignment(write, 3, 4), None);
    let next = d.advance(input(103, Event::Retry, 0));
    assert_eq!(d.assignment(next.operation, 3, 103), Some(Intent::Check(4)));
    d.advance(input(104, Event::Cancel, 0));
    assert_eq!(d.assignment(next.operation, 3, 104), None);
}

#[test]
fn an_old_lighting_receipt_cannot_confirm_a_changed_account() {
    use crate::assistant::Intent;
    for (time, source) in [(2, 4), (1 + MAX_AGE, 3)] {
        let mut d = Direct::default();
        let op = d.turn(1, turn(Choice::Light)).light;
        assert_eq!(d.assignment(op, 3, 1), Some(Intent::Activate));
        assert_eq!(d.assignment(op, source, time), None);
        let receipt = Turn {
            assistant: source,
            lighting: Some(Reply::new(op, LightingResult::Accepted)),
            ..turn(Choice::None)
        };
        let r = d.turn(time, receipt);
        assert_eq!(r.light_outcome, Some(LightingResult::Uncertain));
        assert_eq!(r.light, 0);
        assert_eq!(d.turn(time + 1, receipt).light_outcome, None);
    }
}
#[test]
fn lost_completions_expire_without_retransmission() {
    let mut d = Direct::default();
    let c = d.advance(input(10, LAMP, 0));
    let light = d.turn(12, turn(Choice::Light));
    assert_eq!(light.wait, Some(MAX_AGE - 2));
    let gone = d.advance(input(10 + MAX_AGE, Event::Retry, 0));
    assert_eq!(gone.outcome, Outcome::Unavailable);
    assert_eq!(gone.wait, Some(2));
    assert_eq!(gone.effect, Effect::None);
    assert_eq!(
        d.turn(12 + MAX_AGE, turn(Choice::None)).light_outcome,
        Some(LightingResult::Uncertain)
    );
    assert_eq!(
        d.advance(input(13 + MAX_AGE, Event::Checked, c.operation))
            .outcome,
        Outcome::Ignored
    );
    let fresh = d.advance(input(14 + MAX_AGE, LAMP, 0));
    assert_eq!(
        d.advance(input(15 + MAX_AGE, Event::Uncertain, fresh.operation))
            .outcome,
        Outcome::Refused
    );
}

#[test]
fn fresh_readback_only_and_source_cancellation() {
    let mut d = Direct::default();
    let one = d.advance(input(40, DRC, 0));
    let read = Input {
        started: 39,
        sample: Sample::Matches,
        ..input(41, Event::Uncertain, one.operation)
    };
    assert_eq!(d.advance(read).outcome, Outcome::None);
    assert_eq!(
        d.advance(Input {
            sample: Sample::Matches,
            ..input(42, Event::Observe, 0)
        })
        .outcome,
        Outcome::Confirmed
    );
    d.advance(input(43, DRC, 0));
    assert_eq!(
        d.advance(Input {
            source: 4,
            ..input(44, Event::Observe, 0)
        })
        .outcome,
        Outcome::Changed
    );
    d.advance(input(45, DRC, 0));
    assert_eq!(
        d.advance(Input {
            sample: Sample::Changed,
            ..input(46, Event::Observe, 0)
        })
        .outcome,
        Outcome::Changed
    );
    let check = d.advance(input(47, LAMP, 0));
    let next = d.advance(input(48, DRC, 0));
    assert!(next.replaced);
    assert_eq!(
        d.advance(input(49, Event::Checked, check.operation))
            .operation,
        next.operation
    );
    assert_eq!(
        d.advance(input(50, Event::Cancel, 0)).outcome,
        Outcome::Cancelled
    );
}

#[test]
fn one_shot_lighting_has_an_independent_receipt() {
    let mut d = Direct::default();
    let first = d.turn(1, turn(Choice::Light));
    let second = d.turn(2, turn(Choice::Light));
    assert_eq!(first.effect, Effect::Activate);
    assert_eq!(second.effect, Effect::None);
    let g = d.advance(input(3, LAMP, 0));
    assert_eq!(
        d.turn(
            4,
            Turn {
                lighting: Some(Reply::new(first.light, LightingResult::Uncertain)),
                ..turn(Choice::None)
            }
        )
        .notice,
        2500
    );
    let later = d.advance(input(5000, Event::Retry, 0));
    assert_eq!(later.notice, 0);
    assert_eq!(later.effect, Effect::None);
    assert_eq!(later.operation, g.operation);
    d.advance(input(5001, Event::Reset, 0));
    let other = d.turn(5002, turn(Choice::Light));
    assert_ne!(first.light, other.light);
    assert_eq!(
        d.turn(
            5003,
            Turn {
                lighting: Some(Reply::new(first.light, LightingResult::Accepted)),
                ..turn(Choice::None)
            }
        )
        .light,
        other.light
    );
}

#[test]
fn lighting_message_masks_compression_without_renewing_its_lease() {
    let mut d = Direct::default();
    let operation = d.turn(10, turn(Choice::Light)).light;
    let lights = d.turn(
        20,
        Turn {
            lighting: Some(Reply::new(operation, LightingResult::Accepted)),
            ..turn(Choice::None)
        },
    );
    assert!(lights.lighting && !lights.satisfied);
    let mut drc = input(1000, DRC, 0);
    drc.sample = Sample::Matches;
    let r = d.advance(drc);
    assert!(r.lighting && r.satisfied);
    assert_eq!(r.notice, 1520);
    let revealed = d.advance(input(2520, Event::Observe, 0));
    assert!(!revealed.lighting && !revealed.satisfied);
    assert_eq!(revealed.notice, 980);
    assert_eq!(d.advance(input(3500, Event::Observe, 0)).notice, 0);
}

fn turn(choice: Choice) -> Turn {
    let observation = Observation {
        source: 3,
        started: 10,
        sample: Sample::Different,
    };
    Turn {
        choice,
        assistant: 3,
        available: true,
        current: observation,
        candidate: observation,
        limit: 2,
        timeout: 100,
        ..Default::default()
    }
}

#[test]
fn completed_check_has_priority_over_a_new_target_and_timer() {
    let mut d = Direct::default();
    let lamp = Choice::Button(Target::Outlet { slot: 4, on: true });
    let check = d.turn(10, turn(lamp));
    assert_eq!(check.effect, Effect::Check);
    let pressure = Turn {
        direct: Some(Reply::new(check.operation, Answer::Checked)),
        trigger: Trigger::Retry,
        ..turn(Choice::Light)
    };
    let write = d.turn(11, pressure);
    assert_eq!(write.effect, Effect::Write);
    assert_eq!(write.light, 0);
    assert_eq!(write.answer, Some(Answer::Checked));
    assert_eq!(write.attempt, 1);
    assert!(!write.replaced && !write.selected);
    assert_eq!(
        d.assignment(write.operation, 3, 11),
        Some(crate::assistant::Intent::Set(4, true))
    );
    let stale = d.turn(12, pressure);
    assert_eq!(stale.effect, Effect::Activate);
    assert_eq!(stale.operation, write.operation);
    assert_eq!(stale.answer, None);
    let busy = d.turn(
        13,
        Turn {
            available: false,
            ..turn(lamp)
        },
    );
    assert_eq!(busy.effect, Effect::None);
    assert_eq!(busy.light, stale.light);
}

#[test]
fn preserve_both_results_even_if_the_next_press_finishes_immediately() {
    let mut d = Direct::default();
    let first = d.turn(10, turn(Choice::Button(Target::Compression(1))));
    let light = d.turn(11, turn(Choice::Light));
    let matched = Observation {
        started: 12,
        source: 3,
        sample: Sample::Matches,
    };
    let both = d.turn(
        12,
        Turn {
            direct: Some(Reply::new(first.operation, Answer::Uncertain)),
            lighting: Some(Reply::new(light.light, LightingResult::Refused)),
            candidate: matched,
            current: matched,
            ..turn(Choice::Button(Target::Compression(2)))
        },
    );
    assert_eq!(both.answer, Some(Answer::Uncertain));
    assert_eq!(both.light_outcome, Some(LightingResult::Refused));
    assert_eq!(both.previous, Outcome::Confirmed);
    assert_eq!(both.outcome, Outcome::Already);
    assert!(both.selected && both.satisfied && !both.replaced && both.lighting);
    assert_eq!(both.effect, Effect::None);
    assert_eq!(d.operations(), (0, 0));
}

#[test]
fn reusing_the_observation_never_restarts_a_duplicate_or_loses_a_retry() {
    let mut d = Direct::default();
    let press = turn(Choice::Button(Target::Compression(2)));
    let write = d.turn(10, press);
    let follow = d.turn(
        110,
        Turn {
            direct: Some(Reply::new(write.operation, Answer::Sent)),
            trigger: Trigger::Retry,
            ..press
        },
    );
    assert_eq!(follow.effect, Effect::Write);
    assert!(!follow.selected && !follow.replaced);
    assert_eq!(follow.attempt, 2);
    assert_ne!(follow.operation, write.operation);
    let stale = d.turn(
        111,
        Turn {
            direct: Some(Reply::new(write.operation, Answer::Sent)),
            ..press
        },
    );
    assert_eq!(stale.answer, None);
    assert_eq!(stale.effect, Effect::None);
    assert_eq!(stale.operation, follow.operation);
    let replacement = d.turn(112, turn(Choice::Button(Target::Compression(1))));
    assert!(replacement.replaced && replacement.selected);
    assert_eq!(replacement.attempt, 1);
    assert_eq!(replacement.effect, Effect::Write);
}

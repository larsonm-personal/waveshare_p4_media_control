//! Run the live dial with a fake monotonic clock, including an overnight gap.
use super::*;
use puck_dial::model::{Key, Screen, View};
use puck_panel::Edge;
use puck_policy::dial::browser::{Action, Gesture};
use std::sync::Arc;

fn dial() -> Dial {
    let mut model = Arc::clone(&factory().model);
    Arc::make_mut(&mut model).ceiling = Some(-30.);
    let mut dial = Dial::new(None, Some(model));
    dial.face.settings.dark_after = 1_000;
    dial
}

fn tick(d: &mut Dial, now: u64) -> (Publication, Effects) {
    d.update(
        &Facts {
            now,
            ..Default::default()
        },
        false,
        None,
        None,
    )
    .unwrap()
}

fn room(d: &mut Dial, now: u64, r: &Arc<Reading>, level: Outcome) -> Effects {
    let facts = Facts {
        now,
        readings: Some(Readings {
            receiver: Some(r),
            ..Default::default()
        }),
        received: Receipts {
            level,
            ..Default::default()
        },
        ..Default::default()
    };
    let (_, out) = d.update(&facts, false, None, None).unwrap();
    assert!(out.scene_action.is_none());
    out
}

#[test]
fn repeated_observations_do_not_keep_the_panel_lit_or_wake_it() {
    let mut d = dial();
    let on = Arc::new(receiver());
    room(&mut d, 50, &on, Outcome::None);
    assert_eq!(d.display_deadline(), 1050);
    room(&mut d, 1049, &on, Outcome::None);
    let lit = tick(&mut d, 1049).0;
    let dark = tick(&mut d, 1050).0;
    assert!(dark.dark && !lit.dark && !dark.same_controls(&lit));
    assert_eq!(d.display_deadline(), 0);
    assert_eq!(d.surface.at(233, 411), Key::Wake);
    let day = 86_400_000;
    room(&mut d, day, &on, Outcome::None);
    assert_eq!(d.face.screen, Screen::Dark);
    d.contact(Edge::Down, 233, 411);
    assert!(d.local_contact());
    assert!(!tick(&mut d, day + 1).0.dark);
    assert_eq!(d.display_deadline(), 0);
    assert!(!tick(&mut d, day + 5000).0.dark);
    d.contact(Edge::Up, 233, 411);
    let (_, out) = tick(&mut d, day + 5010);
    assert!(out.action.is_none() && out.scene_action.is_none());
    assert_eq!(d.face.view, View::Home);
    assert_eq!(d.display_deadline(), day + 6010);
    d.contact(Edge::Down, 233, 411);
    d.contact(Edge::Up, 233, 411);
    tick(&mut d, day + 5030);
    assert_eq!(d.face.view, View::Scenes);
}

#[test]
fn only_a_dark_panel_consumes_the_power_key() {
    let mut d = dial();
    tick(&mut d, 0);
    assert!(!d.wake_panel());
    tick(&mut d, 1000);
    assert!(d.wake_panel());
    let (frame, out) = tick(&mut d, 1001);
    assert!(!frame.dark && out.action.is_none() && out.scene_action.is_none());
    assert!(!d.wake_panel());
}

#[test]
fn a_browser_tap_wakes_without_pressing_the_underlying_sector() {
    let mut d = dial();
    tick(&mut d, 0);
    assert!(tick(&mut d, 1000).0.dark);
    for (now, page) in [(1010, View::Home), (1020, View::Scenes)] {
        let facts = Facts {
            now,
            input: Some(Action::Gesture(Gesture::Tap([233, 411, 233, 411]))),
            ..Default::default()
        };
        let (frame, out) = d.update(&facts, false, None, None).unwrap();
        assert!(!frame.dark && out.action.is_none());
        assert_eq!(d.face.view, page);
    }
}

#[test]
fn a_dark_list_scrolls_once_without_sending_a_volume_order() {
    let mut d = dial();
    d.press(Key::Settings);
    tick(&mut d, 0);
    d.turn(-3);
    tick(&mut d, 10);
    let scroll = d.face.list.position();
    assert_ne!(scroll, 0);
    assert!(tick(&mut d, 1010).0.dark);
    d.turn(3);
    let (frame, out) = tick(&mut d, 1020);
    assert!(!frame.dark && out.action.is_none());
    assert_eq!(d.face.list.position(), 0);
}

#[test]
fn turning_against_the_list_limit_cancels_held_and_queued_taps() {
    for queued in [true, false] {
        let mut d = dial();
        d.press(Key::Settings);
        tick(&mut d, 0);
        let original = d.face.settings.dark_after;
        assert_eq!(d.surface.at(233, 143), Key::ScreenTimeout);
        d.contact(Edge::Down, 233, 143);
        if !queued {
            tick(&mut d, 10);
            assert!(d.cue.is_some());
        }
        d.turn(1);
        tick(&mut d, 20);
        assert_eq!(d.face.list.position(), 0);
        assert!(
            d.cue.is_none(),
            "held feedback survived a turn, queued={queued}"
        );
        d.contact(Edge::Up, 233, 143);
        let (_, out) = tick(&mut d, 30);
        assert_eq!(d.face.settings.dark_after, original, "queued={queued}");
        assert!(out.action.is_none() && out.scene_action.is_none());
        d.contact(Edge::Down, 233, 143);
        d.contact(Edge::Up, 233, 143);
        tick(&mut d, 40);
        assert_ne!(d.face.settings.dark_after, original);
    }
}

fn wake(d: &mut Dial) {
    let on = Arc::new(receiver());
    room(d, 0, &on, Outcome::None);
    assert!(tick(d, 1000).0.dark);
    d.turn(-1);
    let out = tick(d, 1100).1;
    assert!(matches!(out.action, Some(Order::Read)));
    assert_eq!(d.volume.session.deadline(), Some(2300));
}

#[test]
fn first_turn_is_relative_to_the_post_wake_level_and_sent_once() {
    let mut d = dial();
    wake(&mut d);
    let mut current = receiver();
    current.zone.db = Some(-47.);
    let write = room(&mut d, 1400, &Arc::new(current.clone()), Outcome::Read);
    assert!(matches!(
        write.action,
        Some(Order::Volume { db: -47.5, .. })
    ));
    assert_eq!(d.volume.session.deadline(), Some(2300));
    assert!(tick(&mut d, 1450).1.action.is_none());
    current.zone.db = Some(-47.5);
    let confirmed = room(&mut d, 1500, &Arc::new(current), Outcome::Sent);
    assert!(confirmed.action.is_none() && !confirmed.stop_turns);
    assert_eq!(d.volume.session.operation(), 0);
}

#[test]
fn a_reverse_turn_cancels_the_probe_and_its_late_reply() {
    let mut d = dial();
    wake(&mut d);
    d.turn(1);
    assert!(tick(&mut d, 1150).1.action.is_none());
    assert_eq!(d.volume.session.operation(), 0);
    assert!(
        room(&mut d, 1200, &Arc::new(receiver()), Outcome::Read)
            .action
            .is_none()
    );
    assert!(tick(&mut d, 1300).1.action.is_none());
}

#[test]
fn changing_source_standby_timeout_and_navigation_drop_the_wake_turn() {
    for reason in ["source", "standby", "timeout", "settings", "missing"] {
        let mut d = dial();
        wake(&mut d);
        let mut current = receiver();
        let mut now = 1250;
        match reason {
            "source" => current.zone.input = "CD".into(),
            "standby" => current.zone.power = avr_control::Power::Standby,
            "timeout" => now = 2300,
            "settings" => d.press(Key::Settings),
            _ => current.zone.db = None,
        }
        let out = room(&mut d, now, &Arc::new(current), Outcome::Read);
        assert!(out.action.is_none(), "{reason}");
        assert_eq!(d.volume.session.operation(), 0, "{reason}");
        assert!(tick(&mut d, now + 1).1.action.is_none());
    }
}

#[test]
fn a_mute_tap_cannot_claim_an_earlier_taps_confirmation() {
    let mut d = dial();
    let mut on = Arc::new(receiver());
    room(&mut d, 0, &on, Outcome::None);
    d.press(Key::Mute);
    let (pending, sent) = tick(&mut d, 10);
    assert!(matches!(sent.action, Some(Order::Mute { muted: true, .. })));

    Arc::make_mut(&mut on).zone.muted = Some(true);
    d.press(Key::Mute);
    let completed = room(&mut d, 100, &on, Outcome::Sent);
    assert!(completed.action.is_none());
    assert_eq!(d.volume.session.operation(), 0);
    let (frame, out) = tick(&mut d, 110);
    assert!(out.action.is_none());
    let notice = frame.feedback.unwrap();
    assert_ne!(notice.id, pending.feedback.unwrap().id);
    assert_eq!(notice.text, "Wait for receiver");

    d.press(Key::Mute);
    let (_, fresh) = tick(&mut d, 200);
    assert!(matches!(
        fresh.action,
        Some(Order::Mute { muted: false, .. })
    ));
}

#[test]
fn busy_worker_keeps_the_original_wake_deadline_and_combines_turns() {
    let mut d = dial();
    let on = Arc::new(receiver());
    room(&mut d, 0, &on, Outcome::None);
    tick(&mut d, 1000);
    d.turn(-1);
    let busy = Facts {
        now: 1100,
        ..Default::default()
    };
    let (waiting, out) = d.update(&busy, true, None, None).unwrap();
    assert!(out.action.is_none());
    assert_eq!(waiting.feedback.unwrap().text, "Waiting for Denon");
    assert_eq!(d.level_wake(), 2300);
    d.turn(-1);
    let (reading, out) = tick(&mut d, 1400);
    assert!(matches!(out.action, Some(Order::Read)));
    assert_eq!(reading.feedback.unwrap().text, "Checking level...");
    d.turn(-1);
    assert!(tick(&mut d, 1450).1.action.is_none());
    let write = room(&mut d, 1500, &on, Outcome::Read);
    assert!(matches!(
        write.action,
        Some(Order::Volume { db: -46.5, .. })
    ));
    assert_eq!(d.volume.session.deadline(), Some(2300));
    assert_eq!(d.level_wake(), 0);
}

#[test]
fn only_the_matching_wake_read_can_start_in_the_same_millisecond() {
    let mut d = dial();
    wake(&mut d);
    let mut current = receiver();
    current.zone.db = Some(-47.);
    let current = Arc::new(current);
    let evidence = volume::Evidence {
        operation: d.volume.session.operation(),
        receipt: 1100,
        started: 1100,
        received: 1813,
        sample: volume::sample(&current.zone),
        source: 1,
    };
    // A coincident timestamp alone does not identify the requested read.
    let unrelated = volume::Evidence {
        operation: evidence.operation + 1,
        received: 1111,
        ..evidence
    };
    d.level_input(1100, 1111, Some(unrelated), 1, 0);
    assert!(room(&mut d, 1111, &current, Outcome::Read).action.is_none());
    assert_eq!(d.volume.session.operation(), evidence.operation);

    d.level_input(1100, 1813, Some(evidence), 1, 0);
    let out = room(&mut d, 1813, &current, Outcome::Read);
    assert!(matches!(out.action, Some(Order::Volume { db: -47.5, .. })));
    assert_eq!(d.volume.session.ticket().unwrap().deadline, 2300);

    d.turn(-1);
    assert!(tick(&mut d, 2299).1.action.is_none());
    assert!(tick(&mut d, 2300).1.stop_turns);
    assert_eq!(d.volume.session.operation(), 0);
    assert_eq!(d.level_wake(), 0);
    assert!(tick(&mut d, 2301).1.action.is_none());
}

#[test]
fn a_reply_from_before_wake_or_disagreeing_with_a_new_poll_cannot_move_the_level() {
    for (start, db, generation) in [(1050, -45., 1), (1150, -44., 1), (1150, -45., 2)] {
        let mut d = dial();
        wake(&mut d);
        let reported = receiver();
        let mut proof = reported.zone.clone();
        proof.db = Some(db);
        let sample = volume::Evidence {
            operation: d.volume.session.operation(),
            receipt: start,
            started: start,
            received: 1200,
            sample: volume::sample(&proof),
            source: 1,
        };
        d.level_input(1200, 1220, Some(sample), generation, 0);
        let out = room(&mut d, 1230, &Arc::new(reported), Outcome::Read);
        assert!(out.action.is_none() && out.stop_turns);
        assert_eq!(d.volume.session.operation(), 0);
    }
}

#[test]
fn an_off_room_wakes_only_the_face() {
    let mut d = dial();
    let mut off = receiver();
    off.zone.power = avr_control::Power::Standby;
    room(&mut d, 0, &Arc::new(off), Outcome::None);
    tick(&mut d, 1000);
    d.turn(1);
    let (frame, out) = tick(&mut d, 1050);
    assert!(!frame.dark);
    assert!(out.action.is_none() && out.scene_action.is_none());
    assert!(!d.scene.pending());
}

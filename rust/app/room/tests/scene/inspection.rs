use super::*;
use puck_policy::scene::{Device, Links, Reason};
use puck_room::{Need, SelectionEffect, Subject};

fn connections() -> Links<'static> {
    Links {
        receiver: true,
        television: true,
        tv_power: true,
        occupied: false,
        switches: &[1, 1],
    }
}

fn cinema() -> Room {
    let mut cfg = config();
    cfg.linked_tv = true;
    cfg.plan.before_power_change.push(quiet());
    cfg.plan.off_lead_ms = 1200;
    let mut film = movie();
    film.switches.after_route.push(Target {
        on: true,
        receiver_on_ms: 1000,
        ..quiet()
    });
    cfg.targets = vec![
        SceneTarget {
            id: "off".into(),
            receiver: Power::Off,
            tv: Power::Off,
            ..Default::default()
        },
        film,
        route("disc", "Blu-ray", Scene::Disc),
    ];
    let mut room = Room::new(cfg);
    room.sample(100);
    room
}

fn compare_first(room: &mut Room, index: usize, links: Links<'_>, now: u64) {
    let h = &mut room.run;
    let before = (h.progress(), h.status(), h.log.lines.len());
    let report = h.inspect(index, &h.seen, &room.avr, links, now).unwrap();
    let first = report.first;
    assert_eq!(before, (h.progress(), h.status(), h.log.lines.len()));
    let cfg = h.cfg.clone();
    assert!(h.select(&cfg.targets[index], now, (index + 1) as u32));
    h.advance(&room.avr.view(), Command::None, false, now, Some(links));
    assert_eq!(first.next, h.status());
    assert_eq!(first.reason, h.progress().reason);
}

#[test]
fn running_movie_waits_for_fresh_codec_and_exposes_the_conditional_change() {
    let mut room = cinema();
    let h = &room.run;
    let view = h
        .inspect(1, &h.seen, &room.avr, connections(), 101)
        .unwrap();
    assert_eq!(view.first.next.command, Command::Observe(Device::Audio));
    assert_eq!(view.quiet_ms, 0);
    assert!(view.steps.iter().take(4).all(|s| s.need == Need::Match));
    let codec = &view.steps[4];
    assert_eq!(codec.need, Need::Condition);
    assert_eq!(codec.goal.matches, Some(true));
    let compression = &view.steps[5];
    assert_eq!(compression.goal.expected, "High");
    assert_eq!(compression.need, Need::Change);
    assert_eq!(h.progress().run, 0);
    assert!(
        h.inspect(3, &h.seen, &room.avr, connections(), 101)
            .is_none()
    );
    compare_first(&mut room, 1, connections(), 101);
}

#[test]
fn shutdown_requires_the_guard_even_if_the_receiver_is_already_off() {
    let mut room = cinema();
    let h = &room.run;
    let view = h
        .inspect(0, &h.seen, &room.avr, connections(), 110)
        .unwrap();
    assert_eq!(view.quiet_ms, 1200);
    assert_eq!(view.steps[0].goal.phase, "power guard");
    assert_eq!(view.steps[1].goal.subject, Subject::Receiver);
    assert_eq!(view.steps[2].goal.subject, Subject::Tv);
    assert_eq!(view.first.next.command.outlet().unwrap().slot, 1);
    room.run.seen.switches[1].record(Power::Off, 120, 120);
    let h = &room.run;
    let view = h
        .inspect(0, &h.seen, &room.avr, connections(), 130)
        .unwrap();
    assert_eq!(view.first.next.phase, Phase::Lead);
    assert_eq!(view.first.next.remaining, 1190);
    room.run.seen.receiver.record(Power::Off, 140, 140);
    room.run.seen.tv.record(Power::Off, 140, 140);
    room.run.seen.switches[1].record(Power::On, 140, 140);
    let h = &room.run;
    let view = h
        .inspect(0, &h.seen, &room.avr, connections(), 150)
        .unwrap();
    assert_eq!(view.steps[0].need, Need::Change);
    assert_eq!(view.quiet_ms, 0);
    compare_first(&mut room, 0, connections(), 150);
}

#[test]
fn cold_start_has_linked_order_and_does_not_reuse_old_sources() {
    let mut room = cinema();
    room.run.seen.receiver.record(Power::Off, 200, 200);
    room.run.seen.tv.record(Power::Off, 200, 200);
    room.run.seen.switches[1].record(Power::Off, 200, 200);
    let h = &room.run;
    let view = h
        .inspect(1, &h.seen, &room.avr, connections(), 205)
        .unwrap();
    assert!(view.linked_change);
    assert_eq!(view.steps[1].goal.subject, Subject::Tv);
    assert_eq!(view.steps[2].goal.subject, Subject::Receiver);
    assert_eq!(view.steps[3].need, Need::Read);
    assert_eq!(view.steps[4].delay_ms, 1000);
    assert_eq!(view.steps[5].goal.matches, None);
    assert_eq!(view.first.next.command, Command::Tv { on: true });
    let no_wake = Links {
        tv_power: false,
        ..connections()
    };
    let view = h.inspect(1, &h.seen, &room.avr, no_wake, 205).unwrap();
    assert_eq!(view.steps[1].need, Need::Unavailable);
    compare_first(&mut room, 1, no_wake, 205);
}

#[test]
fn link_failures_distinguish_a_required_later_switch_from_an_optional_one() {
    let missing = Links {
        switches: &[1],
        ..connections()
    };
    let mut room = cinema();
    room.run.seen.switches[1] = Default::default();
    let h = &room.run;
    let view = h.inspect(1, &h.seen, &room.avr, missing, 110).unwrap();
    assert_eq!(view.first.reason, Reason::Unlinked);
    assert_eq!(view.steps[3].need, Need::Unlinked);
    assert!(!view.steps[3].optional);
    compare_first(&mut room, 1, missing, 110);
    let mut room = cinema();
    std::sync::Arc::make_mut(&mut room.run.cfg).targets[1]
        .switches
        .after_route[0]
        .required = false;
    room.run.seen.switches[1] = Default::default();
    let h = &room.run;
    let view = h.inspect(1, &h.seen, &room.avr, missing, 110).unwrap();
    assert_eq!(view.first.reason, Reason::None);
    assert!(view.steps[3].optional);
    assert_eq!(view.steps[3].need, Need::Unlinked);
    compare_first(&mut room, 1, missing, 110);
    for at in [360, 610, 860] {
        room.run
            .advance(&room.avr.view(), Command::None, false, at, Some(missing));
    }
    assert_ne!(room.run.progress().reason, Reason::Unlinked);
}

#[test]
fn input_preview_expires_and_cannot_consume_a_previous_dispatch_barrier() {
    let mut room = cinema();
    let h = &room.run;
    let view = h
        .inspect(2, &h.seen, &room.avr, connections(), 110)
        .unwrap();
    assert_eq!(view.steps[2].need, Need::Change);
    let old = h
        .inspect(2, &h.seen, &room.avr, connections(), 100 + MAX_AGE)
        .unwrap();
    assert!(old.steps.iter().all(|s| s.need == Need::Read));
    assert!(old.steps.iter().any(|s| s.goal.note == "stale"));
    compare_first(&mut room, 2, connections(), 110);
    let h = &mut room.run;
    let ticket = h.progress().ticket;
    assert_ne!(ticket, 0);
    let again = h
        .inspect(2, &h.seen, &room.avr, connections(), 115)
        .unwrap();
    assert_eq!(again.selection, SelectionEffect::AlreadyPending);
    let other = h
        .inspect(1, &h.seen, &room.avr, connections(), 115)
        .unwrap();
    assert_eq!(other.selection, SelectionEffect::Replace);
    assert!(other.first.prior);
    assert_eq!(h.progress().ticket, ticket);
    h.cancel(120);
    let idle = h
        .inspect(1, &h.seen, &room.avr, connections(), 125)
        .unwrap();
    assert!(idle.first.prior);
    assert_eq!(idle.selection, SelectionEffect::Start);
    compare_first(&mut room, 1, connections(), 125);
    assert!(!room.run.delivery(puck_room::Receipt::Sent, 126, ticket));
    assert_eq!(room.run.progress().ticket, 0);
}

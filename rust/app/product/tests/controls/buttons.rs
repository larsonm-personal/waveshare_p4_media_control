use super::*;
use puck_policy::assistant::Intent;
use room::{ButtonState, Manual, Power, Selected, State};

struct Room {
    direct: EquipmentControl,
    avr: Reading,
    seen: State,
    out: Effects,
    log: Log,
}
fn config() -> puck_product::config::Config {
    let mut cfg = (*factory().model).clone();
    cfg.timeout = 500;
    cfg.max_attempts = 2;
    cfg
}
fn lamp() -> Equipment {
    Equipment::Accessory {
        target: "lamp".into(),
        on: true,
    }
}
fn movie() -> Equipment {
    Equipment::Lighting("movie".into())
}
fn reply(operation: u64, direct: Outcome) -> ButtonResults {
    let mut results = ButtonResults::default();
    results.record_direct(operation, direct);
    results
}
fn retry() -> ButtonResults {
    let mut results = ButtonResults::default();
    results.retry = true;
    results
}

impl Room {
    fn new() -> Self {
        let mut direct = EquipmentControl::default();
        direct.configure(&config(), 0);
        direct.linked.insert("movie".into());
        let seen = State {
            switches: vec![Default::default()],
            ..Default::default()
        };
        Self {
            direct,
            avr: receiver(),
            seen,
            out: Effects::default(),
            log: Log::default(),
        }
    }
    fn press(&mut self, now: u64, action: Equipment) -> bool {
        self.update(now, Some(action), ButtonResults::default())
    }
    fn update(&mut self, now: u64, action: Option<Equipment>, data: ButtonResults) -> bool {
        let state = ButtonState {
            receiver: Some(&self.avr),
            switches: &[],
            seen: &self.seen,
            can_switch: true,
            can_light: true,
        };
        self.out = Effects::default();
        let selected = action.map(|action| Selected { action, slot: 0 });
        let confirmed = self.direct.update(
            ButtonUpdate {
                selected,
                state: &state,
                replies: &data,
                now,
                reserved: false,
            },
            &mut self.out,
            &mut self.log,
        );
        if let Some(order) = &self.out.action {
            let status = self.direct.status;
            let grant = match order {
                Order::Light(_) => Intent::Activate,
                Order::Check(_) => Intent::Check(0),
                Order::Outlet(_, on) => Intent::Set(0, *on),
                Order::Compression(_) => {
                    assert_ne!(status.operation, 0);
                    return confirmed;
                }
                _ => panic!("unexpected {}", order.key()),
            };
            let id = if grant == Intent::Activate {
                status.light
            } else {
                status.operation
            };
            assert_eq!(
                self.direct
                    .control
                    .assignment(id, self.direct.assistant, now),
                Some(grant)
            );
        }
        confirmed
    }
    fn signal(&mut self) -> &mut Signal {
        self.avr.signal.as_mut().unwrap()
    }
    fn report(&mut self, at: u64, power: Power) {
        assert!(self.seen.switches[0].record(power, at, at));
    }
    fn last(&self) -> &str {
        &self.log.lines.back().unwrap().1
    }
    fn id(&self) -> u64 {
        self.direct.status.operation
    }
    fn light(&self) -> u64 {
        self.direct.status.light
    }
    fn notice(&self) -> &str {
        self.direct.feedback().notice
    }
}

#[test]
fn compression_matches_the_standalone_controller() {
    let mut room = Room::new();
    let mut log = Log::default();
    let mut goal = Manual::new(config().into()).compression;
    let level = Compression::Low;
    assert!(goal.request(level, &room.avr, 10, &mut log));
    assert_eq!(
        goal.poll(Some(&room.avr), 10, &mut log, true).0,
        Some(level)
    );
    assert!(!room.press(10, Equipment::Compression(level)));
    assert!(matches!(
        room.out.action,
        Some(Order::Compression(Compression::Low))
    ));
    let first = room.id();
    goal.sent(20, &mut log, "Denon HTTP", true);
    room.update(20, None, reply(first, Outcome::Uncertain));
    assert!(room.out.action.is_none());
    assert_eq!(room.out.check, Some(490));
    assert!(!goal.request(level, &room.avr, 30, &mut log));
    room.press(30, Equipment::Compression(level));
    assert_eq!(room.id(), first);
    assert_eq!(room.out.check, Some(480));
    room.update(510, None, ButtonResults::default());
    assert!(room.out.action.is_none());
    assert_eq!(
        goal.poll(Some(&room.avr), 510, &mut log, true).0,
        Some(level)
    );
    room.update(510, None, retry());
    let second = room.id();
    assert_ne!(first, second);
    assert!(matches!(
        room.out.action,
        Some(Order::Compression(Compression::Low))
    ));
    room.update(515, None, reply(first, Outcome::Blocked));
    assert_eq!(room.id(), second);
    goal.sent(520, &mut log, "Denon HTTP", false);
    room.update(520, None, reply(second, Outcome::Sent));
    room.signal().compression = Some(level);
    assert!(goal.poll(Some(&room.avr), 550, &mut log, false).1);
    assert!(room.update(550, None, ButtonResults::default()));
    assert!(!room.direct.busy());
    assert_eq!(room.notice(), goal.notice);
    assert_eq!(room.log.lines, log.lines);
    room.update(3050, None, ButtonResults::default());
    assert!(room.notice().is_empty());
    assert!(room.press(3051, Equipment::Compression(level)));
    assert!(room.out.action.is_none());
    assert_eq!(room.notice(), "DRC Low already set");
}

#[test]
fn new_receiver_evidence_or_cancellation_retires_the_retry() {
    let changes: [fn(&mut Room); 6] = [
        |r| r.signal().codec = "Dolby Atmos".into(),
        |r| r.signal().loudness = Some(false),
        |r| r.avr.zone.mode = "Stereo".into(),
        |r| r.avr.zone.input = "BD".into(),
        |r| r.direct.generation = 3,
        |r| r.direct.cancel(2, &mut r.log),
    ];
    for change in changes {
        let mut room = Room::new();
        room.direct.signal_at = Some(1);
        room.press(1, Equipment::Compression(Compression::High));
        let op = room.id();
        assert_ne!(op, 0);
        change(&mut room);
        room.update(3, None, reply(op, Outcome::Uncertain));
        assert!(!room.direct.busy() && room.out.action.is_none());
        assert!(room.last().contains("cancelled."));
        room.update(600, None, retry());
        assert!(room.out.action.is_none());
    }
}

#[test]
fn switches_need_fresh_evidence_and_lighting_is_one_shot() {
    let mut room = Room::new();
    room.report(1, Power::Off);
    room.press(5, lamp());
    assert!(matches!(room.out.action, Some(Order::Check(_))));
    room.update(6, None, reply(room.id(), Outcome::Checked));
    assert!(room.out.action.is_none() && !room.direct.busy());
    room.press(10, lamp());
    room.report(11, Power::Off);
    room.update(12, None, reply(room.id(), Outcome::Checked));
    assert!(matches!(&room.out.action,Some(Order::Outlet(role,true)) if role=="lamp"));
    room.update(15, None, reply(room.id(), Outcome::Uncertain));
    assert_eq!(room.out.check, Some(497));
    room.update(512, None, retry());
    assert!(matches!(room.out.action, Some(Order::Check(_))));
    room.report(513, Power::On);
    room.update(514, None, reply(room.id(), Outcome::Checked));
    assert!(room.out.action.is_none() && !room.direct.busy());
    assert!(room.last().contains("HA lamp on confirmed"));
    room.press(520, movie());
    assert!(matches!(room.out.action, Some(Order::Light(_))));
    room.press(521, movie());
    assert!(room.out.action.is_none());
    let mut result = ButtonResults::default();
    result.record_light(room.light(), Outcome::Uncertain);
    room.update(530, None, result);
    assert_eq!(room.light(), 0);
    room.update(540, None, retry());
    assert!(room.out.action.is_none());
    assert_eq!(room.notice(), "Lights uncertain");
}

#[test]
fn concurrent_light_and_receiver_results_keep_their_own_tickets() {
    let mut room = Room::new();
    room.press(1, Equipment::Compression(Compression::Low));
    let first = room.id();
    room.press(2, movie());
    let lighting = room.light();
    room.signal().compression = Some(Compression::Low);
    let mut results = reply(first, Outcome::Uncertain);
    results.record_light(lighting, Outcome::Accepted);
    assert!(room.update(3, Some(Equipment::Compression(Compression::Off)), results));
    assert!(matches!(
        room.out.action,
        Some(Order::Compression(Compression::Off))
    ));
    assert_eq!(room.notice(), "Lights accepted");
    let second = room.id();
    assert_ne!(first, second);
    assert_eq!(room.light(), 0);
    let count = room.log.lines.len();
    let mut stale = reply(first, Outcome::Sent);
    stale.record_light(lighting, Outcome::Refused);
    room.update(4, None, stale);
    assert_eq!(room.log.lines.len(), count);
    assert!(room.out.action.is_none());
    assert_eq!(room.id(), second);
    room.report(5, Power::Off);
    room.update(5, Some(lamp()), reply(second, Outcome::Sent));
    assert!(matches!(room.out.action, Some(Order::Check(_))));
    assert!(room.last().contains("New target"));
    room.report(7, Power::Off);
    let mut checked = reply(room.id(), Outcome::Checked);
    checked.retry = true;
    room.update(8, Some(movie()), checked);
    assert!(matches!(room.out.action, Some(Order::Outlet(..))));
    assert_eq!(room.light(), 0);
}

#[test]
fn unchanged_readback_wakes_the_room_without_authorizing_a_write() {
    let mut room = Room::new();
    room.report(1, Power::Off);
    room.press(5, lamp());
    let check = room.id();
    room.report(6, Power::Off);
    let mut receipts = Receipts::default();
    receipts.buttons.record_direct(check, Outcome::Unchanged);
    assert!(!receipts.empty());
    room.update(7, None, receipts.buttons);
    assert!(room.out.action.is_none());
    assert_eq!(room.id(), check);
    assert!(room.log.lines.is_empty());
    receipts.buttons.record_direct(check, Outcome::None);
    assert!(receipts.empty());

    // A delivery on the checking channel is also insufficient.
    room.update(8, None, reply(check, Outcome::Sent));
    assert!(room.out.action.is_none());
    assert_eq!(room.id(), check);
    assert!(room.log.lines.is_empty());

    room.update(9, None, reply(check, Outcome::Checked));
    assert!(matches!(room.out.action, Some(Order::Outlet(_, true))));
    let write = room.id();
    assert_ne!(write, check);
    room.update(10, None, reply(write, Outcome::Uncertain));
    assert_eq!(
        room.last(),
        "Sent HA lamp on via Home Assistant. Reply lost"
    );
}

#[test]
fn reinstall_invalidates_both_old_channels_even_at_the_same_time() {
    let mut room = Room::new();
    room.press(10, Equipment::Compression(Compression::Low));
    room.press(10, movie());
    let mut stale = reply(room.id(), Outcome::Confirmed);
    stale.record_light(room.light(), Outcome::Accepted);
    assert_ne!(room.light(), 0);
    room.direct.configure(&config(), 10);
    assert_eq!((room.id(), room.light()), (0, 0));
    assert!(room.notice().is_empty());
    room.direct.linked.insert("movie".into());
    room.press(10, Equipment::Compression(Compression::Low));
    room.press(10, movie());
    let ids = (room.id(), room.light());
    assert_ne!(ids.0, 0);
    assert_ne!(ids.1, 0);
    let count = room.log.lines.len();
    room.update(10, None, stale);
    assert_eq!((room.id(), room.light()), ids);
    assert_eq!(room.log.lines.len(), count);
    assert!(room.notice().is_empty());
    assert!(room.out.action.is_none());
}

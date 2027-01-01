use puck_policy::scene::*;

const OFF: Selection = Selection {
    row: 1,
    revision: 3,
    shutdown: true,
};
const PLAY: Selection = Selection {
    row: 2,
    revision: 3,
    shutdown: false,
};
const QUIET: Task = Task {
    outlet: OutletCommand::new(0, false),
    settle: 0,
};

fn at(value: Power, ms: u64) -> Observed {
    Observed {
        value,
        time: Sample {
            started: Some(ms),
            stable: 0,
        },
    }
}

struct Room {
    receiver: Observed,
    tv: Observed,
    outlet: Observed,
    route: &'static str,
    targets: [Option<Task>; 3],
}

impl Default for Room {
    fn default() -> Self {
        Self {
            receiver: at(Power::On, 0),
            tv: at(Power::On, 0),
            outlet: at(Power::On, 0),
            route: "DVD",
            targets: [None; 3],
        }
    }
}

impl World for Room {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        self.targets[stage as usize].into_iter()
    }
    fn outlet(&self, _: u8) -> Observed {
        self.outlet
    }
    fn seen(&self) -> Readings<'_> {
        Readings {
            receiver: self.receiver,
            tv: self.tv,
            input: self.route,
            input_time: self.receiver.time,
            target_input: "DVD",
            tv_port: "",
            tv_time: self.tv.time,
            target_port: "",
        }
    }
}

fn plan(receiver: Power) -> Plan {
    Plan {
        receiver,
        tv: Power::Unknown,
        check_input: false,
        check_port: false,
        lead: 0,
        linked: false,
        settings: 0,
        limits: Limits::new(100, 2).unwrap(),
    }
}
fn poll(c: &mut Lifecycle, room: &Room, now: u64) -> Decision {
    c.poll(room, now, Command::default(), &AudioFacts::default(), None)
        .unwrap();
    c.current()
}

#[test]
fn a_local_guard_stops_the_run_without_claiming_a_device_refusal() {
    for (event, reason) in [
        (Receipt::NotSent, Reason::NotSent),
        (Receipt::Refused, Reason::Refused),
    ] {
        let mut c = Lifecycle::default();
        let room = Room::default();
        let p = plan(Power::Off);
        assert_eq!(c.select(OFF, false, p, &room, 10), Some(1));
        poll(&mut c, &room, 10);
        let ticket = c.progress().ticket;
        assert!(c.receipt(ticket, event, 15));
        assert_eq!(c.progress().status, Status::Blocked);
        assert_eq!(c.progress().reason, reason);
        assert!(!c.receipt(ticket, Receipt::Sent, 16));
        assert!(
            c.poll(&room, 500, Command::default(), &AudioFacts::default(), None)
                .is_none()
        );
        assert_eq!(c.select(OFF, true, p, &room, 501), Some(2));
    }
}

#[test]
fn duplicate_does_not_refund_attempts_and_cancel_wins_at_deadline() {
    let mut c = Lifecycle::default();
    let room = Room::default();
    let p = plan(Power::Off);
    assert_eq!(c.select(OFF, false, p, &room, 10), Some(1));
    assert_eq!(poll(&mut c, &room, 10).attempt, 1);
    let first = c.progress();
    assert!(first.ticket != 0 && first.deadline == 210 && first.wake == 60);
    assert_eq!(c.select(OFF, false, p, &room, 70), Some(1));
    assert_eq!(c.progress(), first);
    assert!(c.receipt(first.ticket, Receipt::Uncertain, 80));
    assert!(!c.receipt(first.ticket, Receipt::Refused, 81));
    assert_eq!(poll(&mut c, &room, 110).phase, Phase::Confirming);
    assert_eq!(poll(&mut c, &room, 210).phase, Phase::Failed);
    assert_eq!(c.progress().status, Status::Blocked);
    assert_eq!(c.select(PLAY, true, p, &room, 211), Some(1));
    assert_eq!(c.select(OFF, true, p, &room, 212), Some(2));
    let late = poll(&mut c, &room, 212);
    assert_eq!(late.attempt, 1);
    let second = c.progress().ticket;
    assert!(!c.receipt(first.ticket, Receipt::Sent, 220));
    assert_eq!(c.progress().ticket, second);
    c.cancel(412);
    assert!(!c.receipt(second, Receipt::Sent, 412));
    assert!(
        c.poll(&room, 412, Command::default(), &AudioFacts::default(), None)
            .is_none()
    );
    assert_eq!(c.progress().status, Status::Following);
}

#[test]
fn inherited_outlet_write_needs_a_new_read_even_on_a_matching_replacement() {
    let mut c = Lifecycle::default();
    let mut room = Room {
        targets: [Some(QUIET), None, None],
        ..Room::default()
    };
    let p = plan(Power::Unknown);
    c.select(OFF, false, p, &room, 0);
    assert_eq!(poll(&mut c, &room, 0).command.device(), Device::Outlet);
    let ticket = c.progress().ticket;
    assert!(c.receipt(ticket, Receipt::Sent, 2));
    room.targets[0] = Some(Task {
        outlet: OutletCommand::new(0, true),
        ..QUIET
    });
    c.select(PLAY, false, p, &room, 3);
    assert_eq!(poll(&mut c, &room, 3).phase, Phase::Finishing);
    assert!(c.assignment(3).is_none());
    room.outlet = at(Power::Off, 4);
    let update = poll(&mut c, &room, 4);
    assert_eq!(
        (update.phase, update.command.power()),
        (Phase::Send, Power::On)
    );
    assert!(c.assignment(5).is_some());
    assert!(!c.receipt(ticket, Receipt::Refused, 5));
    assert!(c.receipt(c.progress().ticket, Receipt::Uncertain, 5));
    assert!(c.assignment(5).is_none());
    room.outlet = at(Power::On, 5);
    assert_ne!(poll(&mut c, &room, 7).phase, Phase::Ready);
    room.outlet = at(Power::On, 8);
    assert_eq!(poll(&mut c, &room, 8).phase, Phase::Ready);
}

#[test]
fn shutdown_preflights_the_tv_and_required_roles_before_any_send() {
    let mut room = Room {
        targets: [Some(QUIET), None, Some(QUIET)],
        ..Room::default()
    };
    let p = Plan {
        tv: Power::Off,
        linked: true,
        lead: 80,
        ..plan(Power::Off)
    };
    let mut c = Lifecycle::default();
    let mut links = Links {
        receiver: true,
        television: true,
        tv_power: false,
        occupied: false,
        switches: &[0],
    };
    for (now, reason) in [(1, Reason::Unavailable), (2, Reason::Unlinked)] {
        c.select(OFF, false, p, &room, now);
        c.poll(
            &room,
            now,
            Command::default(),
            &AudioFacts::default(),
            Some(links),
        );
        assert_eq!(c.progress().reason, reason);
        assert_eq!(c.progress().ticket, 0);
        links.tv_power = true;
    }
    room.outlet = at(Power::Off, 5);
    c.select(OFF, true, p, &room, 5);
    assert_eq!(poll(&mut c, &room, 5).phase, Phase::Lead);
    assert!(c.progress().display(c.current()).waiting);
    assert!(!c.progress().display(c.current()).retry_off);
    assert_eq!(poll(&mut c, &room, 80).phase, Phase::Missing);
    room.outlet = at(Power::Off, 81);
    assert_eq!(poll(&mut c, &room, 81).command.device(), Device::Receiver);
    c.receipt(c.progress().ticket, Receipt::Sent, 81);
    room.receiver = at(Power::Off, 82);
    assert_eq!(poll(&mut c, &room, 82).command.device(), Device::Tv);
    c.receipt(c.progress().ticket, Receipt::Sent, 82);
    room.tv = at(Power::Off, 83);
    room.tv.time.stable = 83;
    assert_eq!(poll(&mut c, &room, 83).phase, Phase::Missing);
    room.receiver = at(Power::Off, 84);
    assert_eq!(poll(&mut c, &room, 84).phase, Phase::Ready);
    c.observe(p, &room, 85);
    assert_eq!(c.progress().notice_until, 2284);
    assert_eq!(c.progress().display(c.current()), Display::default());
    room.outlet = at(Power::On, 86);
    c.observe(p, &room, 86);
    assert_eq!(c.progress().reason, Reason::Guard);
    assert_eq!(c.progress().notice_until, 0);
    assert!(c.progress().display(c.current()).retry_off);
    assert_eq!(c.progress().status, Status::Blocked);
    assert!(c.assignment(86).is_none());
}

#[test]
fn only_a_new_selection_can_write_after_a_manual_route_change() {
    let mut room = Room::default();
    let p = Plan {
        check_input: true,
        ..plan(Power::On)
    };
    let mut c = Lifecycle::default();
    c.select(PLAY, false, p, &room, 0);
    assert_eq!(poll(&mut c, &room, 0).phase, Phase::Ready);
    room.route = "CD";
    c.observe(p, &room, 20);
    assert_eq!(c.progress().notice_until, 0);
    assert_eq!(c.progress().status, Status::Following);
    assert_eq!(c.progress().reason, Reason::Changed);
    assert_eq!(c.current().command.device(), Device::Input);
    assert_eq!(c.progress().ticket, 0);
    c.connect(false);
    assert_eq!(c.select(PLAY, false, p, &room, 21), Some(1));
    assert!(!c.pending());
    c.connect(true);
    assert_eq!(c.select(PLAY, false, p, &room, 22), Some(2));
    let new = Selection {
        revision: 4,
        ..PLAY
    };
    assert_eq!(c.select(new, false, p, &room, 23), Some(3));
    c.disconnected();
    assert_eq!(c.progress().reason, Reason::Disconnected);
    assert_eq!(c.progress().ticket, 0);
}

#[test]
fn a_withdrawn_job_can_finish_but_not_confirm_the_next_run() {
    let mut c = Lifecycle::default();
    let mut room = Room {
        targets: [Some(QUIET), None, None],
        ..Room::default()
    };
    let p = plan(Power::Unknown);
    c.select(OFF, false, p, &room, 0);
    poll(&mut c, &room, 0);
    let old = c.progress().ticket;
    c.cancel(1);
    room.targets[0] = Some(Task {
        outlet: OutletCommand::new(0, true),
        ..QUIET
    });
    c.select(PLAY, false, p, &room, 2);
    for (now, occupied) in [(10, true), (20, true), (30, false)] {
        room.outlet = at(Power::On, now);
        let links = Links {
            receiver: true,
            television: true,
            tv_power: true,
            switches: &[1],
            occupied,
        };
        c.poll(
            &room,
            now,
            Command::default(),
            &AudioFacts::default(),
            Some(links),
        );
        assert_eq!(c.current().phase, Phase::Finishing);
        assert_eq!(c.progress().ticket, 0);
    }
    assert!(!c.receipt(old, Receipt::Refused, 30));
    room.outlet = at(Power::Off, 31);
    assert_eq!(poll(&mut c, &room, 31).phase, Phase::Send);
    assert_ne!(c.progress().ticket, old);
}

#[test]
fn outlet_storage_boundaries_reject_uninstalled_targets_and_waits() {
    let p = plan(Power::Unknown);
    for (count, slot) in [
        (0, 0),
        (1, 0),
        (1, 1),
        (2, 1),
        (2, 2),
        (255, 255),
        (PORTS, 255),
    ] {
        let room = Room {
            targets: [
                Some(Task {
                    outlet: OutletCommand::new(slot, false),
                    ..QUIET
                }),
                None,
                None,
            ],
            ..Room::default()
        };
        let mut run = Lifecycle::for_outlets(count);
        run.select(OFF, false, p, &room, 0).unwrap();
        let step = poll(&mut run, &room, 0);
        if usize::from(slot) < count {
            assert_eq!(step.phase, Phase::Send);
            assert_eq!(
                step.command,
                Command::Outlet(OutletCommand::new(slot, false))
            );
            assert!(run.assignment(0).is_some());
        } else {
            assert_eq!(step.phase, Phase::Failed);
            assert_eq!(run.progress().ticket, 0);
            assert!(run.assignment(0).is_none());

            let mut sequence = Sequence::for_outlets(count);
            sequence.start(p, &room, 0);
            let waiting = Command::Outlet(OutletCommand::new(slot, false));
            let (answer, _) = sequence.poll(&room, 1, waiting, &AudioFacts::default());
            assert_eq!(answer.phase, Phase::Failed);
            assert!(sequence.assignment(1).is_none());
        }
    }
}

#[test]
fn changing_or_reusing_outlet_storage_never_reuses_an_old_permission() {
    let room = Room {
        targets: [Some(QUIET), None, None],
        ..Room::default()
    };
    let mut run = Lifecycle::for_outlets(1);
    let mut ticket = 0;
    for (i, count) in [1, 1, PORTS, 2, 1].into_iter().enumerate() {
        let now = 10 * i as u64;
        run.install_outlets(count);
        assert_eq!(run.progress().status, Status::Following);
        assert!(!run.receipt(ticket, Receipt::Sent, now));
        assert_eq!(
            run.select(OFF, false, plan(Power::Unknown), &room, now),
            Some(i as u64 + 1)
        );
        let step = poll(&mut run, &room, now);
        assert_eq!(step.phase, Phase::Send);
        assert_eq!(step.attempt, 1);
        let fresh = run.progress().ticket;
        assert!(fresh > ticket);
        assert!(!run.receipt(ticket, Receipt::Sent, now + 1));
        ticket = fresh;
    }
    assert!(run.receipt(ticket, Receipt::Sent, 100));
}

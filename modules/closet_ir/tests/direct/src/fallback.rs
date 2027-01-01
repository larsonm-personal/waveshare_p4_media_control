//! Rehearse one discrete standby retry using the real scene worker. This
//! fixture is the only qualified frame. No binding or user data enters it.
use super::client::{self, Delivery};
use avr_control::{Command as AvrCommand, Power as AvrPower, Zone};
use puck_policy::scene::*;
use tokio::time::{Duration, Instant};

const OFF: Selection = Selection {
    row: 1,
    revision: 42,
    shutdown: true,
};
const STANDBY: Command = Command::Receiver { on: false };
const LEAD: u64 = 3000;
const RETRY: u64 = LEAD + 4000;

fn sample(value: Power, at: u64) -> Observed {
    Observed {
        value,
        time: Sample {
            started: Some(at),
            stable: 0,
        },
    }
}

struct Room {
    outlets: [Observed; 2],
    receiver: Observed,
    zone: Zone<'static>,
}

impl Room {
    fn ready(at: u64) -> Self {
        Self {
            outlets: [sample(Power::Off, at); 2],
            receiver: sample(Power::On, at),
            zone: Zone::parse("ON", "BD", "-40", "OFF", "Stereo").unwrap(),
        }
    }
    fn standby(&mut self, at: u64) {
        self.receiver = sample(Power::Off, at);
        self.zone.power = AvrPower::Standby;
    }
}
impl World for Room {
    fn tasks(&self, stage: Stage) -> impl Iterator<Item = Task> + Clone {
        let count = if stage == Stage::Guard { 2 } else { 0 };
        (0..count).map(|slot| Task {
            outlet: OutletCommand::new(slot, false),
            settle: 0,
        })
    }
    fn outlet(&self, slot: u8) -> Observed {
        self.outlets[usize::from(slot)]
    }
    fn seen(&self) -> Readings<'_> {
        Readings {
            receiver: self.receiver,
            input: self.zone.input,
            input_time: self.receiver.time,
            ..Default::default()
        }
    }
}

fn poll(worker: &mut Lifecycle, room: &Room, now: u64) {
    worker.poll(room, now, Command::None, &AudioFacts::default(), None);
}

struct Attempt {
    worker: Lifecycle,
    original: Zone<'static>,
    run: u64,
    first: u64,
}

impl Attempt {
    fn plan() -> Plan {
        Plan {
            receiver: Power::Off,
            tv: Power::Unknown,
            check_input: false,
            check_port: false,
            linked: false,
            lead: LEAD,
            limits: Limits::new(4000, 2).unwrap(),
            settings: 0,
        }
    }

    fn lost_reply() -> Self {
        let mut worker = Lifecycle::default();
        worker.install_outlets(2);
        let mut room = Room::ready(0);
        let plan = Self::plan();
        let run = worker.select(OFF, false, plan, &room, 0).unwrap();
        poll(&mut worker, &room, 0);
        assert_eq!(worker.current().phase, Phase::Lead);
        room = Room::ready(LEAD);
        poll(&mut worker, &room, LEAD);
        let decision = worker.current();
        assert_eq!(
            (decision.command, decision.phase, decision.attempt),
            (STANDBY, Phase::Send, 1)
        );
        let first = worker.progress().ticket;
        assert!(worker.receipt(first, Receipt::Uncertain, LEAD + 1));
        Self {
            worker,
            original: room.zone,
            run,
            first,
        }
    }

    fn authorized(&self, room: &Room, ticket: u64, now: u64) -> bool {
        let status = self.worker.progress();
        let d = self.worker.current();
        status.run == self.run
            && status.selection == OFF
            && status.status == Status::Pending
            && ticket != 0
            && status.ticket == ticket
            && ticket != self.first
            && now < status.deadline
            && d.phase == Phase::Send
            && d.command == STANDBY
            && d.attempt == 2
            && room
                .zone
                .allows_write(self.original, AvrCommand::Power(AvrPower::Standby))
            && room.receiver.value == Power::On
            && room.outlets.iter().all(|p| p.value == Power::Off)
            && room
                .outlets
                .iter()
                .chain([&room.receiver])
                .all(|p| p.time.at_least(RETRY) && p.time.fresh(now, MAX_AGE))
    }

    // Consume the attempt. Only the second scene ticket can replace an IP
    // retry. There is no second IR call on failure or ambiguous delivery.
    pub async fn rehearse(mut self, cancel: bool) -> Delivery {
        let mut room = Room::ready(RETRY);
        poll(&mut self.worker, &room, RETRY);
        let ticket = self.worker.progress().ticket;
        let start = Instant::now();
        let mut first = true;
        let result = client::send(start + Duration::from_millis(4000), || {
            let now = RETRY + start.elapsed().as_millis() as u64;
            if !first && cancel {
                self.worker.cancel(now);
            }
            first = false;
            self.authorized(&room, ticket, now)
        })
        .await;
        if cancel {
            assert_eq!(result, Delivery::Cancelled);
            assert!(!self.worker.receipt(ticket, Receipt::Sent, RETRY + 1));
            return result;
        }
        let at = RETRY + start.elapsed().as_millis() as u64;
        let receipt = match result {
            Delivery::Submitted => Receipt::Sent,
            Delivery::Uncertain => Receipt::Uncertain,
            _ => Receipt::NotSent,
        };
        assert!(self.worker.receipt(ticket, receipt, at));
        assert!(!self.worker.receipt(self.first, Receipt::Sent, at + 1));
        assert!(!self.authorized(&room, ticket, at + 1));
        if matches!(receipt, Receipt::Sent | Receipt::Uncertain) {
            poll(&mut self.worker, &room, at + 1);
            assert_eq!(self.worker.progress().status, Status::Pending);
            room.standby(at + 2);
            poll(&mut self.worker, &room, at + 2);
            assert_eq!(self.worker.progress().status, Status::Confirmed);
        } else {
            assert_eq!(self.worker.progress().status, Status::Blocked);
        }
        result
    }
}

pub async fn retry(cancel: bool) -> Delivery {
    Attempt::lost_reply().rehearse(cancel).await
}

pub fn stopped() {
    let blocked = |change: fn(&mut Room)| {
        let mut attempt = Attempt::lost_reply();
        let mut room = Room::ready(RETRY);
        change(&mut room);
        poll(&mut attempt.worker, &room, RETRY);
        let ticket = attempt.worker.progress().ticket;
        assert!(!attempt.authorized(&room, ticket, RETRY));
        attempt.worker.progress().status
    };
    assert_eq!(blocked(|r| r.standby(RETRY)), Status::Confirmed);
    blocked(|r| r.receiver = Observed::default());
    blocked(|r| r.receiver = sample(Power::On, RETRY - 1));
    blocked(|r| r.zone.input = "MPLAY");
    blocked(|r| r.zone.muted = Some(true));
    blocked(|r| r.outlets[0] = Observed::default());
    blocked(|r| r.outlets[1] = sample(Power::On, RETRY));
    blocked(|r| r.outlets[1].time.stable = RETRY - 1);
    blocked(|r| r.outlets[0].time.started = Some(RETRY - 1));
    let mut attempt = Attempt::lost_reply();
    let room = Room::ready(RETRY);
    poll(&mut attempt.worker, &room, RETRY);
    let ticket = attempt.worker.progress().ticket;
    assert!(attempt.authorized(&room, ticket, RETRY));
    attempt.worker.disconnected();
    assert!(!attempt.authorized(&room, ticket, RETRY));
    // A new selection revokes a prepared send, even if both scenes
    // request the same standby command.
    let mut attempt = Attempt::lost_reply();
    poll(&mut attempt.worker, &room, RETRY);
    let ticket = attempt.worker.progress().ticket;
    let new_run = attempt
        .worker
        .select(
            Selection { row: 2, ..OFF },
            false,
            Attempt::plan(),
            &room,
            RETRY + 1,
        )
        .unwrap();
    assert_ne!(attempt.run, new_run);
    assert!(!attempt.authorized(&room, ticket, RETRY + 1));
    assert!(!attempt.worker.receipt(ticket, Receipt::Sent, RETRY + 2));

    // The final delivery might have succeeded even with a lost reply.
    // A still-awake receiver can only trigger more reads until expiry.
    for receipt in [Receipt::Sent, Receipt::Uncertain] {
        let mut attempt = Attempt::lost_reply();
        poll(&mut attempt.worker, &room, RETRY);
        let progress = attempt.worker.progress();
        assert!(attempt.worker.receipt(progress.ticket, receipt, RETRY + 1));
        for now in [RETRY + 2, progress.deadline - 1, progress.deadline] {
            poll(&mut attempt.worker, &Room::ready(now), now);
            assert_eq!(attempt.worker.progress().ticket, 0);
            assert!(!attempt.worker.receipt(progress.ticket, Receipt::Sent, now));
        }
        assert_eq!(attempt.worker.progress().status, Status::Blocked);
        assert_eq!(attempt.worker.progress().reason, Reason::Timeout);
    }
    println!("IR guarded retry checks passed");
}

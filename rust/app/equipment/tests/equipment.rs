//! The real equipment queue, with channels standing in for network delays.
use puck_equipment::*;
use puck_policy::level::session::Ticket;
use puck_profiles::Subscription;
use puck_room::device::Outcome;
use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicUsize, Ordering::SeqCst},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

#[path = "equipment/soak.rs"]
mod soak;

#[derive(Default)]
struct Notices {
    room: AtomicUsize,
    worker: AtomicUsize,
}
impl Notifications for Notices {
    fn wake_worker(&self) {
        self.worker.fetch_add(1, SeqCst);
    }
    fn wake_room(&self) {
        self.room.fetch_add(1, SeqCst);
    }
}

struct Delay {
    entered: Sender<()>,
    release: Receiver<()>,
}
#[derive(Default)]
struct Peer {
    blocked: Option<Delay>,
    source: u32,
    now: u64,
    writes: usize,
    explicit_reads: usize,
    heartbeat: bool,
    receiving: bool,
    resets: Vec<String>,
}
const TIMEOUT: Duration = Duration::from_secs(5);
impl Peer {
    fn hold(&mut self) -> (Receiver<()>, Sender<()>) {
        let (entered, start) = mpsc::channel();
        let (end, release) = mpsc::channel();
        self.blocked = Some(Delay { entered, release });
        (start, end)
    }
}
impl Driver for Peer {
    fn reset(&mut self, subscription: &Subscription) {
        self.resets.push(subscription.address().to_owned());
    }
    fn period(&self) -> u32 {
        250
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if let Some(delay) = self.blocked.take() {
            delay.entered.send(()).unwrap();
            delay.release.recv_timeout(TIMEOUT).unwrap();
        }
        if check.manual {
            assert!(matches!(job.op, Op::Poll));
            self.explicit_reads += 1;
        }
        sample.route_pending = self.receiving;
        if self.receiving {
            return Response::default();
        }
        sample.sampled = self.now;
        sample.source = self.source;
        sample.heartbeat = self.heartbeat;
        sample.snapshot = Snapshot::Shield(Arc::new(player_clients::android::Reading {
            on: Some(matches!(job.op, Op::Poll)),
            app: self.now.to_string(),
            ..Default::default()
        }));
        if !matches!(job.op, Op::Send) || check.cancelled() {
            return Response::default();
        }
        self.writes += 1;
        let mut reply = Response::status(Outcome::Sent);
        if let Reservation::Level(ticket) = job.reservation {
            reply.evidence.operation = ticket.operation;
        }
        reply.evidence.started = self.now;
        reply.evidence.received = self.now + 50;
        reply
    }
}

#[derive(Default)]
struct Task {
    run: Runner,
    driver: Peer,
}
impl Task {
    fn step(&mut self, w: &Worker<Notices>, at: u64) -> Option<u32> {
        self.driver.now = at;
        self.run.step(w, &mut self.driver, || at)
    }
    fn stall(&mut self, w: &Worker<Notices>, during_read: impl FnOnce()) -> Option<u32> {
        let (entered, release) = self.driver.hold();
        thread::scope(|scope| {
            let read = scope.spawn(|| self.step(w, 100));
            entered.recv_timeout(TIMEOUT).unwrap();
            during_read();
            release.send(()).unwrap();
            read.join().unwrap()
        })
    }
}
fn write(operation: u64) -> Job {
    let mut job = Job::new(Op::Send);
    job.reservation = Reservation::Level(Ticket {
        operation,
        ..Ticket::default()
    });
    job
}
fn ready() -> (Worker<Notices>, Task, Sample) {
    let mut task = Task::default();
    task.driver.source = 1;
    let worker = Worker::new(Notices::default());
    let mut sample = Sample::default();
    assert_eq!(task.step(&worker, 10), Some(250));
    assert!(worker.read(&mut sample).0);
    assert_ne!(sample.generation, 0);
    (worker, task, sample)
}

#[test]
fn an_unresponsive_assistant_does_not_delay_a_receiver_write() {
    let (ha, mut assistant, _) = ready();
    let (avr, mut receiver, mut sample) = ready();
    let mut job = write(22);
    job.sources.receiver = avr.pin(&sample);
    assistant.stall(&ha, || {
        assert!(avr.submit(job).is_ok());
        receiver.stall(&avr, || {
            assert!(avr.busy());
            assert!(avr.submit(write(23)).is_err());
        });
        assert!(avr.busy());
        assert!(avr.submit(write(24)).is_err());
        receiver.step(&avr, 200);
        let (_, reply) = avr.read(&mut sample);
        let evidence = reply.unwrap().response.evidence;
        assert_eq!(
            (evidence.operation, evidence.started, evidence.received),
            (22, 100, 150)
        );
        assert_eq!(evidence.source, u64::from(sample.generation));
        assert_eq!(sample.sampled, 200);
        assert!(matches!(&sample.snapshot, Snapshot::Shield(r) if r.on == Some(true)));
        assert!(!avr.busy());
        assert!(!avr.read(&mut sample).0);
    });
    assert_eq!(receiver.driver.writes, 1);
}

#[test]
fn independent_cancellations_before_a_write() {
    let (worker, mut task, mut sample) = ready();
    let requests = [
        (
            Reservation::Level(Ticket {
                operation: 25,
                ..Ticket::default()
            }),
            Cancellation::Level(25),
        ),
        (Reservation::Direct(25), Cancellation::Direct(25)),
        (Reservation::Light(25), Cancellation::Light(25)),
        (
            Reservation::Scene {
                run: 25,
                ticket: 17,
            },
            Cancellation::Scene(25),
        ),
    ];
    for (reservation, cancel) in requests {
        for cancel_right_request in [false, true] {
            let mut job = Job::new(Op::Send);
            job.reservation = reservation;
            assert!(worker.submit(job).is_ok());
            assert_eq!(
                worker.scene_pending(),
                matches!(reservation, Reservation::Scene { .. })
            );
            task.stall(&worker, || {
                worker.revoke(Cancellation::Level(24));
                worker.revoke(Cancellation::Direct(24));
                worker.revoke(Cancellation::Light(24));
                worker.revoke(Cancellation::Scene(17)); // step ticket, not a run
                for (_, other) in requests {
                    if other != cancel {
                        worker.revoke(other);
                    }
                }
                if cancel_right_request {
                    worker.revoke(cancel);
                }
            });
            let (_, reply) = worker.read(&mut sample);
            let expected = if cancel_right_request {
                Outcome::Blocked
            } else {
                Outcome::Sent
            };
            assert_eq!(
                reply.unwrap().response.delivery,
                expected,
                "{reservation:?}"
            );
            assert!(!worker.busy());
        }
    }
    assert_eq!(task.driver.writes, requests.len());
}

#[test]
fn each_source_keeps_its_own_generation() {
    let counters = [1, 2, 3, 4, 5, 6].map(|n| Arc::new(AtomicU32::new(n)));
    let [receiver, tv, shield, assistant, config, owner] = counters.each_ref().map(Pin::latest);
    let pins = Sources {
        receiver,
        tv,
        shield,
        assistant,
        config,
        owner,
        ..Sources::default()
    };
    let initial = pins.captured();
    assert_eq!(
        (
            initial.receiver,
            initial.tv,
            initial.shield,
            initial.assistant,
            initial.config,
            initial.owner
        ),
        (1, 2, 3, 4, 5, 6)
    );
    assert!(pins.current());
    for (i, counter) in counters.iter().enumerate() {
        counter.fetch_add(100, SeqCst);
        assert!(!pins.current());
        assert_eq!(pins.captured(), initial);
        let now = pins.latest();
        let values = [
            now.receiver,
            now.tv,
            now.shield,
            now.assistant,
            now.config,
            now.owner,
        ];
        assert_eq!(values[i], i as u32 + 101);
        counter.fetch_sub(100, SeqCst);
    }
}

#[test]
fn reconfiguration_retires_the_old_link_and_ignores_its_reply() {
    let (worker, mut task, mut sample) = ready();
    let owner = Arc::new(AtomicU32::new(7));
    let sources = Sources {
        receiver: worker.pin(&sample),
        owner: Pin::latest(&owner),
        ..Sources::default()
    };
    let mut job = write(1);
    job.sources = sources.clone();
    assert!(worker.submit(job).is_ok());
    let wait = task.stall(&worker, || {
        owner.fetch_add(2, SeqCst);
        assert_eq!(sources.latest().owner, 9);
        assert_eq!(sources.captured().owner, 7);
        worker.configure(Subscription::Cast("new".into()));
        assert!(!worker.busy());
        assert!(worker.submit(write(2)).is_ok());
    });
    assert_eq!(wait, None);
    assert_eq!(task.driver.writes, 0);
    assert!(worker.read(&mut sample).1.is_none());
    assert!(worker.busy());
    assert!(!sources.current());
    task.step(&worker, 200);
    assert_eq!(task.driver.resets.last().unwrap(), "new");
    let Completed::Send(job) = worker.read(&mut sample).1.unwrap().request else {
        panic!("Expected a control receipt");
    };
    assert_eq!(job.reservation, write(2).reservation);
    assert_eq!(task.driver.writes, 1);
}

#[test]
fn a_return_to_the_same_input_does_not_restore_authority() {
    let (worker, mut task, mut sample) = ready();
    let mut job = write(1);
    job.sources.receiver = worker.pin(&sample);
    for source in [2, 1] {
        task.driver.source = source;
        task.step(&worker, 100);
    }
    assert!(!job.sources.current());
    assert!(worker.read(&mut sample).0);
    assert_eq!(sample.source, 1);
    assert!(worker.submit(job).is_ok());
    task.step(&worker, 200);
    assert_eq!(
        worker.read(&mut sample).1.unwrap().response.delivery,
        Outcome::Blocked
    );
    let mut late = write(2);
    late.expires = 300;
    assert!(worker.submit(late).is_ok());
    task.step(&worker, 300);
    let reply = worker.read(&mut sample).1.unwrap();
    assert_eq!(reply.response.delivery, Outcome::Blocked);
    assert!(matches!(reply.response.result, Err(ref reason) if reason.contains("expired")));
    assert_eq!(task.driver.writes, 0);
}

#[test]
fn a_partial_report_revokes_the_old_route_until_a_complete_sample_even_if_unchanged() {
    let (worker, mut task, mut sample) = ready();
    let pins = |s: &Sample| Sources {
        tv: worker.pin(s),
        ..Sources::default()
    };
    let original = pins(&sample);
    assert!(original.current());

    task.driver.receiving = true;
    task.step(&worker, 20);
    assert!(
        !original.current(),
        "revoke before the room collects the fragment"
    );
    let serial = worker.generation();
    assert!(worker.read(&mut sample).0);
    let during = pins(&sample);
    assert!(!during.current());
    assert_eq!(sample.sampled, 10);
    task.step(&worker, 30);
    assert_eq!(worker.generation(), serial);
    assert!(worker.read(&mut sample).0);
    assert!(!pins(&sample).current());

    // Same source, ordinarily just a heartbeat. The room needs a new pin.
    task.driver.receiving = false;
    task.driver.heartbeat = true;
    task.step(&worker, 40);
    assert!(worker.read(&mut sample).0);
    assert_eq!(sample.sampled, 40);
    assert!(!sample.heartbeat && !sample.route_pending);
    assert!(pins(&sample).current());
    assert!(!original.current() && !during.current());
}

#[test]
fn heartbeats_refresh_the_timestamp_without_replacing_a_receipt() {
    let (worker, mut task, mut sample) = ready();
    let Snapshot::Shield(original) = &sample.snapshot else {
        panic!("expected a Shield reading")
    };
    let original = original.clone();
    let pin = worker.pin(&sample);
    let subscription = worker.subscription_version();
    task.driver.heartbeat = true;
    let notifications = worker.notify.room.load(SeqCst);
    task.step(&worker, 350);
    assert_eq!(worker.notify.room.load(SeqCst), notifications);
    assert!(worker.read(&mut sample).0);
    assert!(matches!(&sample.snapshot, Snapshot::Shield(r) if Arc::ptr_eq(r, &original)));
    assert_eq!(sample.sampled, 350);
    assert_eq!(sample.generation, pin.seen);
    assert!(sample.heartbeat);
    task.step(&worker, 350);
    assert!(!worker.read(&mut sample).0);

    assert!(worker.submit(write(27)).is_ok());
    task.step(&worker, 400);
    for at in 450..=452 {
        task.step(&worker, at);
    }
    assert_eq!(worker.notify.room.load(SeqCst), notifications + 1);
    let reply = worker.read(&mut sample).1.unwrap();
    assert!(!sample.heartbeat);
    assert_eq!(sample.sampled, 452);
    assert_eq!(
        (
            reply.response.evidence.operation,
            reply.response.evidence.started
        ),
        (27, 400)
    );
    task.driver.source += 1;
    task.step(&worker, 500);
    assert_eq!(worker.notify.room.load(SeqCst), notifications + 2);
    assert!(worker.read(&mut sample).0);
    assert_ne!(sample.generation, pin.seen);
    assert_eq!(worker.subscription_version(), subscription);
    worker.configure(Subscription::Offline);
    assert_ne!(worker.subscription_version(), subscription);
}

#[test]
fn refresh_during_a_read_survives_a_queued_command_but_not_a_reconfiguration() {
    let (worker, mut task, mut sample) = ready();
    let delay = task.stall(&worker, || {
        worker.refresh();
        worker.refresh();
        assert!(worker.submit(write(1)).is_ok());
    });
    assert_eq!(delay, None);
    assert_eq!(task.step(&worker, 101), None);
    assert_eq!(task.driver.writes, 1);
    assert_eq!(task.driver.explicit_reads, 0);
    assert!(worker.read(&mut sample).1.is_some());
    assert_eq!(task.step(&worker, 104), Some(250));
    assert_eq!(task.driver.explicit_reads, 1);
    worker.refresh();
    worker.configure(Subscription::Offline);
    task.step(&worker, 106);
    assert_eq!(task.driver.explicit_reads, 1);
}

#[test]
fn recovery_ignores_a_retired_completion_and_a_busy_queue() {
    use puck_policy::room::dispatch::Worker as Target;
    use puck_profiles::Endpoint;
    use puck_room::device::Order;
    let mut log = recovery::Recovery::default();
    let (worker, mut task, mut sample) = ready();
    let key = || Job {
        submitted: Some(Box::new(Submitted {
            order: Order::ShieldKey("select".into()),
            origin: Default::default(),
            shown: Shown::Shield(1),
            target: Target::Shield,
        })),
        ..Job::new(Op::Send)
    };
    assert!(worker.submit_tracked(key(), &mut log).is_ok());
    assert!(worker.submit_tracked(key(), &mut log).is_err());
    task.stall(&worker, || worker.configure(Subscription::Offline));
    assert!(worker.read_tracked(&mut sample, &mut log).1.is_none());
    assert_eq!(
        log.counts(Endpoint::Shield),
        recovery::Counts {
            queued: 1,
            ..Default::default()
        }
    );
    assert_eq!(task.driver.writes, 0);
    task.step(&worker, 150);
    worker.read_tracked(&mut sample, &mut log);
    assert!(worker.submit_tracked(key(), &mut log).is_ok());
    task.step(&worker, 200);
    assert!(worker.read_tracked(&mut sample, &mut log).1.is_some());
    assert!(worker.read_tracked(&mut sample, &mut log).1.is_none());
    assert_eq!(task.driver.writes, 1);
    assert_eq!(
        log.counts(Endpoint::Shield),
        recovery::Counts {
            queued: 2,
            reports: 1,
            ..Default::default()
        }
    );
}

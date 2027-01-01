//! Replace scheduling luck with one repeatable sequence of interleavings.
//! The driver can lose the link between sending a command and returning
//! its receipt. The real queue, receiver parser and observation logic run.
use super::*;
use denon_client::{Reading, reply::zone};
use puck_policy::approval::{BrowserId, Origin, Review};

const SEED: u32 = 0x504c4159;
const ZONE: &[u8] = include_bytes!("../../../../clients/denon/fixtures/disc.xml");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    Normal,
    Truncated,
    NoReply,
    Expired,
    Cancel,
    Replaced,
    Late,
    Stale,
    ChangedOwner,
}
use Fault::*;

struct ReceiverLink<'a> {
    worker: &'a Worker<Notices>,
    poll: ReceiverPoll,
    fault: Fault,
    now: u64,
    writes: u64,
}
impl Driver for ReceiverLink<'_> {
    fn period(&self) -> u32 {
        250
    }
    fn reset(&mut self, _: &Subscription) {
        self.poll.reset("test")
    }
    fn run(&mut self, job: &Job, sample: &mut Sample, check: &Check) -> Response {
        if matches!(job.op, Op::Poll) {
            let length = if self.fault == Truncated {
                self.now as usize % (ZONE.len() - 8)
            } else {
                ZONE.len()
            };
            let reading = zone(&ZONE[..length]).map(|zone| Reading { zone, signal: None });
            self.poll
                .publish(sample, reading, self.now, self.now + 1, false, None);
            return Response::default();
        }
        if self.fault == Replaced {
            self.worker.configure(Subscription::Offline);
        }
        if check.cancelled() {
            return Response::default();
        }
        self.writes += 1;
        if self.fault == Late {
            // The command left before the worker lost its lease.
            self.worker.configure(Subscription::Offline);
        }
        Response::status(if self.fault == NoReply {
            Outcome::Uncertain
        } else {
            Outcome::Sent
        })
    }
}

#[test]
fn seeded_equipment_and_access() {
    const FAULTS: [Fault; 9] = [
        Normal,
        Truncated,
        NoReply,
        Expired,
        Cancel,
        Replaced,
        Late,
        Stale,
        ChangedOwner,
    ];
    let worker = Worker::new(Notices::default());
    let mut run = Runner::default();
    let mut link = ReceiverLink {
        worker: &worker,
        poll: ReceiverPoll::default(),
        fault: Normal,
        now: 1,
        writes: 0,
    };
    let mut sample = Sample::default();
    let (other, mut peer, mut separate) = ready();
    let mut review = Review::default();
    let owner = Arc::new(AtomicU32::new(1));
    let mut seed = SEED;
    let mut counts = [0; FAULTS.len()];
    let mut previous = 0;
    for step in 1..=8192 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let choice = (seed >> 16) as usize % FAULTS.len();
        counts[choice] += 1;
        let fault = FAULTS[choice];
        let at = step * 100;
        let context = || format!("seed={SEED:x} step={step} {fault:?}");
        link.now = at;
        link.fault = Normal;
        run.step(&worker, &mut link, || at);
        assert!(
            worker.read(&mut sample).0 && sample.receiver().is_some(),
            "{}",
            context()
        );
        let window = review.open(at, BrowserId::new([seed as u8; 16])).unwrap();
        let auth = Origin::Browser(window);
        let ticket = review.begin(at, auth, step).unwrap();
        assert!(
            review.finish(at, previous, auth, step).is_none(),
            "{}",
            context()
        );
        previous = ticket.id;
        let mut job = write(step);
        job.sources.owner = Pin::latest(&owner);
        job.sources.receiver = worker.pin(&sample);
        link.fault = fault;
        match fault {
            Expired => job.expires = at,
            Stale => worker.configure(Subscription::Offline),
            Truncated => {
                run.step(&worker, &mut link, || at);
                assert!(
                    worker.read(&mut sample).0 && sample.receiver().is_none(),
                    "{}",
                    context()
                );
            }
            ChangedOwner => {
                owner.fetch_add(1, SeqCst);
                review.open(at, window.owner).unwrap();
            }
            _ => {}
        }
        assert!(worker.submit(job).is_ok(), "{}", context());
        assert!(worker.submit(write(step)).is_err(), "{}", context());
        if fault == Cancel {
            worker.revoke(Cancellation::Level(step));
            assert!(review.cancel(ticket.id));
        }
        let before = link.writes;
        // Another link must make progress while the first command is outstanding.
        assert!(other.submit(write(step)).is_ok());
        peer.step(&other, at);
        assert_eq!(
            other.read(&mut separate).1.unwrap().response.delivery,
            Outcome::Sent
        );
        assert_eq!(peer.driver.writes as u64, step);
        run.step(&worker, &mut link, || at);
        let receipt = worker.read(&mut sample).1;
        let sent = matches!(fault, Normal | Late | NoReply);
        assert_eq!(link.writes - before, u64::from(sent), "{}", context());
        match fault {
            Late | Replaced => assert!(receipt.is_none(), "{}", context()),
            _ => {
                let delivery = receipt.unwrap().response.delivery;
                let expected = match fault {
                    Normal => Outcome::Sent,
                    NoReply => Outcome::Uncertain,
                    _ => Outcome::Blocked,
                };
                assert_eq!(delivery, expected, "{}", context());
            }
        }
        assert!(
            !worker.busy() && worker.read(&mut sample).1.is_none(),
            "{}",
            context()
        );
        let revision = if fault == Stale { step + 1 } else { step };
        let when = if fault == Expired {
            ticket.deadline
        } else {
            at + 5
        };
        let allowed = review.finish(when, ticket.id, auth, revision);
        assert_eq!(
            allowed.is_some(),
            !matches!(fault, Expired | Cancel | ChangedOwner | Stale),
            "{}",
            context()
        );
        assert!(review.finish(when, ticket.id, auth, revision).is_none());
    }
    assert!(counts.iter().all(|n| *n > 700), "{counts:?}");
    link.fault = Normal;
    run.step(&worker, &mut link, || 999_900);
    assert!(worker.read(&mut sample).0 && sample.receiver().is_some());
    let before = link.writes;
    let mut last = write(8193);
    last.sources.receiver = worker.pin(&sample);
    assert!(worker.submit(last).is_ok());
    run.step(&worker, &mut link, || 1_000_000);
    assert_eq!(
        worker.read(&mut sample).1.unwrap().response.delivery,
        Outcome::Sent
    );
    assert_eq!(link.writes, before + 1);
}

#[test]
fn policy_time_approval_race() {
    for start in [0, 299_000] {
        for cancel_first in [false, true] {
            for offset in [-1, 0, 1] {
                let mut review = Review::default();
                let window = review.open(0, BrowserId::new([7; 16])).unwrap();
                let auth = Origin::Browser(window);
                let ticket = review.begin(start, auth, 1).unwrap();
                let due = (start + 120_000).min(window.deadline);
                assert_eq!(ticket.deadline, due);
                let now = due.checked_add_signed(offset).unwrap();
                if cancel_first {
                    assert!(review.cancel(ticket.id));
                }
                let accepted = review.finish(now, ticket.id, auth, 1);
                assert_eq!(accepted.is_some(), !cancel_first && now < due);
                assert!(!review.cancel(ticket.id));
                assert!(review.finish(now, ticket.id, auth, 1).is_none());
                assert_eq!(review.permits(now, window), now < window.deadline);
            }
        }
    }
}

#[test]
fn policy_time_one_fresh_write_after_sleep() {
    for now in [299, 300, 301, 86_400_000] {
        let (worker, mut task, mut sample) = ready();
        let mut old = write(1);
        old.expires = 300;
        assert!(worker.submit(old).is_ok());
        task.step(&worker, now);
        let delivery = worker.read(&mut sample).1.unwrap().response.delivery;
        let sent = usize::from(now < 300);
        assert_eq!(
            delivery,
            if sent == 1 {
                Outcome::Sent
            } else {
                Outcome::Blocked
            }
        );
        assert_eq!(task.driver.writes, sent);
        // Re-enter at the same timestamp after a missed poll. No catch-up burst.
        task.step(&worker, now);
        assert!(worker.read(&mut sample).1.is_none());
        assert_eq!(task.driver.writes, sent);
        assert!(worker.submit(write(2)).is_ok());
        task.step(&worker, now + 1);
        assert_eq!(
            worker.read(&mut sample).1.unwrap().response.delivery,
            Outcome::Sent
        );
        assert_eq!(task.driver.writes, sent + 1);
        assert!(!worker.busy());
    }
}

use puck_webmin::{
    Answer, Problem,
    inbox::{Client, Inbox},
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

type Controller = Rc<Cell<u32>>;
const TIMEOUT: Duration = Duration::from_secs(5);

fn connect() -> (Inbox<Controller, ()>, Client<Controller>) {
    let mut client = None;
    let inbox = Inbox::open(|sender| {
        client = Some(sender);
        Ok::<_, ()>(())
    })
    .unwrap();
    (inbox, client.unwrap())
}

#[test]
fn controller_stays_on_the_owner_thread_and_handles_each_call_once() {
    let (inbox, client) = connect();
    let mut controller = Controller::default();
    let (wake, ready) = channel();
    let handler = thread::spawn(move || {
        let trigger = || wake.send(()).unwrap();
        let seen = client
            .call(trigger, |state| {
                state.set(state.get() + 1);
                Ok(state.get())
            })
            .unwrap();
        assert_eq!(seen, 1);
        let stale: Answer<()> = client.call(trigger, |_| Err(Problem::conflict("Stale")));
        assert_eq!(stale.unwrap_err().status, 409);
    });
    for _ in 0..2 {
        ready.recv_timeout(TIMEOUT).unwrap();
        assert!(inbox.process(&mut controller));
    }
    handler.join().unwrap();
    assert!(!inbox.process(&mut controller));
    assert_eq!(controller.get(), 1);
}

struct Server(Receiver<Answer<()>>);

impl Drop for Server {
    fn drop(&mut self) {
        // A real transport waits for the handler during shutdown. Bound
        // this test so a regression in field order fails instead of hanging.
        let result = self
            .0
            .recv_timeout(TIMEOUT)
            .expect("handler still waiting at shutdown");
        assert_eq!(result.unwrap_err().status, 503);
    }
}

#[test]
fn changing_the_lease_releases_a_waiting_handler_before_the_server_joins() {
    let (wake, ready) = channel();
    let (reply, done) = channel();
    let mut task = None;
    let old = Inbox::open(|client: Client<Controller>| {
        task = Some(thread::spawn(move || {
            let result = client.call(
                || wake.send(()).unwrap(),
                |state| {
                    state.set(99);
                    Ok(())
                },
            );
            reply.send(result).unwrap();
        }));
        Ok::<_, ()>(Server(done))
    })
    .unwrap();
    ready.recv_timeout(TIMEOUT).unwrap();
    drop(old);
    task.unwrap().join().unwrap();
    let mut controller = Controller::default();
    let (new, _client) = connect();
    assert!(!new.process(&mut controller));
    assert_eq!(controller.get(), 0);
}

#[test]
fn failed_start_or_closed_listener_never_wakes_or_dispatches() {
    let mut client = None;
    let failed = Inbox::<Controller, ()>::open(|sender| {
        client = Some(sender);
        Err("could not listen")
    });
    assert!(matches!(failed, Err("could not listen")));
    let (live, old) = connect();
    drop(live);
    for sender in [client.unwrap(), old] {
        let result: Answer<()> = sender.call(|| panic!("stale wake"), |_| panic!("stale request"));
        assert_eq!(result.unwrap_err().status, 503);
    }
}

#[test]
fn an_early_reply_survives_and_an_occupied_slot_rejects_extra_work() {
    let (inbox, client) = connect();
    let mut controller = Controller::default();
    let answer = client.call(
        || {
            // The controller can finish before the caller starts waiting.
            // A second request cannot replace or stall the one in the queue.
            let second: Answer<()> = client.call(
                || panic!("occupied queue woke owner"),
                |_| panic!("extra request ran"),
            );
            assert_eq!(second.unwrap_err().status, 503);
            assert!(inbox.process(&mut controller));
        },
        |state| {
            state.set(43);
            Ok(state.get())
        },
    );
    assert_eq!(answer.unwrap(), 43);
    assert_eq!(controller.get(), 43);
    assert!(!inbox.process(&mut controller));
}

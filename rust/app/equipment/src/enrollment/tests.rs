use super::*;
use crate::{Completed, Notifications, Runner, Sample, Worker, drivers::Assistant};
use assistant_client::{Choice, Choices};
use puck_config::roles::Switch;
use puck_profiles::{Record, Store, Subscription, account};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const URL: &str = "https://test.invalid";
const TOKEN: &str = "test.token";

#[derive(Clone, Default)]
struct Fixture {
    record: Rc<RefCell<Option<Vec<u8>>>>,
    unavailable: Rc<Cell<bool>>,
    reads: Rc<Cell<usize>>,
}

impl Store for Fixture {
    fn read(&self, record: Record) -> Result<Option<Vec<u8>>> {
        assert_eq!(record.name, account::RECORD.name);
        Ok(self.record.borrow().clone())
    }
    fn replace(&self, record: Record, value: Option<&[u8]>) -> Result<()> {
        assert_eq!(record.name, account::RECORD.name);
        *self.record.borrow_mut() = value.map(<[u8]>::to_vec);
        Ok(())
    }
    fn seal(&self, _: &str, context: &str, token: &str) -> Result<String> {
        assert_eq!(context, URL);
        assert_eq!(token, TOKEN);
        Ok("sealed:fixture".into())
    }
    fn open(&self, _: &str, context: &str, record: &str, _: usize) -> Result<Secret<String>> {
        assert_eq!(context, URL);
        assert_eq!(record, "sealed:fixture");
        Ok(Secret::new(TOKEN.into()))
    }
}

impl Access for Fixture {
    fn lookup(&self, origin: &str, token: &str, what: Choices) -> Result<Vec<Choice>> {
        self.reads.set(self.reads.get() + 1);
        assert_eq!(what, Choices::Switches);
        assert_eq!(origin, URL);
        assert_eq!(token, TOKEN);
        if self.unavailable.get() {
            return Err("Test server offline".into());
        }
        Ok(vec![Choice {
            id: "light.lamp".into(),
            name: "Lamp".into(),
            state: "on".into(),
        }])
    }
}

struct Notices;
impl Notifications for Notices {
    fn wake_worker(&self) {}
    fn wake_room(&self) {}
}

fn roles() -> Roles {
    Roles {
        switches: vec![Switch {
            id: "lamp".into(),
            ..Switch::default()
        }],
        ..Roles::default()
    }
}

fn selection() -> Selection {
    Selection {
        switches: BTreeMap::from([("lamp".into(), "light.lamp".into())]),
        lighting: None,
    }
}

fn run(db: &Fixture, mut job: Job, expected: Purpose) -> Result<Reply> {
    let worker = Worker::new(Notices);
    let mut driver = Assistant::new(db.clone());
    job.approval = 42;
    assert!(worker.submit(job).is_ok());
    Runner::default().step(&worker, &mut driver, || 10);
    let done = worker.read(&mut Sample::default()).1.unwrap();
    let Completed::Setup { purpose, approval } = done.request else {
        panic!("setup returned a control receipt");
    };
    assert_eq!(purpose, expected);
    assert_eq!(approval, 42);
    done.response.result
}

#[test]
fn retry_a_failed_preview_and_only_save_an_accepted_assignment() {
    let db = Fixture::default();
    let roles = roles();
    let (session, job) = Session::start(&roles, URL.into(), Secret::new(TOKEN.into()), false);
    let Reply::Public(list) = run(&db, job, Purpose::Account).unwrap() else {
        panic!()
    };
    assert_eq!(list["choices"]["light.lamp"]["label"], "Lamp");
    assert!(!list.to_string().contains(TOKEN));
    let select = |review| session.select(&roles, URL.into(), selection(), review);
    db.unavailable.set(true);
    assert!(run(&db, select(Review::Preview), Purpose::Account).is_err());
    db.unavailable.set(false);
    let Reply::Public(preview) = run(&db, select(Review::Preview), Purpose::Account).unwrap()
    else {
        panic!()
    };
    assert_eq!(preview, json!({"states":{"lamp":"on"}}));
    let stale = run(&db, select(Review::Assign), Purpose::Assign).unwrap();
    drop(stale);
    assert!(db.record.borrow().is_none());
    let Reply::Account(change) = run(&db, select(Review::Assign), Purpose::Assign).unwrap() else {
        panic!()
    };
    assert!(db.record.borrow().is_none());
    change.apply(&db).unwrap();
    assert_eq!(db.reads.get(), 5);
    let saved = Account::load(&db, &roles).unwrap().unwrap();
    assert_eq!(saved.switch("lamp").unwrap().1.entity, "light.lamp");
}

#[test]
fn import_is_deferred_and_an_unchanged_file_needs_no_server() {
    let db = Fixture::default();
    let roles = roles();
    let file = json!({"origin": URL, "switches":{"lamp":{"entity_id":"light.lamp"}}});
    let token = Secret::new(json!({"version":1,"token":TOKEN}).to_string().into_bytes());
    let job = import(&roles, file.to_string().into_bytes(), token);
    let Reply::Account(change) = run(&db, job, Purpose::Usb).unwrap() else {
        panic!()
    };
    assert!(db.record.borrow().is_none());
    change.apply(&db).unwrap();
    db.unavailable.set(true);
    let bytes = account::render(&db, &roles, false).unwrap().into_bytes();
    let job = import(&roles, bytes, Secret::default());
    assert!(matches!(run(&db, job, Purpose::Usb), Ok(Reply::Empty)));
    assert_eq!(db.reads.get(), 1);
}

#[test]
fn retiring_a_request_releases_the_session_even_before_reading_the_receipt() {
    for processed in [false, true] {
        let worker = Worker::new(Notices);
        let (session, job) = Session::start(&roles(), URL.into(), Secret::new(TOKEN.into()), false);
        let weak = Arc::downgrade(&session.0);
        drop(session);
        assert!(worker.submit(job).is_ok());
        assert!(weak.upgrade().is_some());
        if processed {
            let mut driver = Assistant::new(Fixture::default());
            Runner::default().step(&worker, &mut driver, || 0);
            assert!(worker.busy());
        } else {
            worker.configure(Subscription::Offline);
            assert!(!worker.busy());
        }
        assert!(weak.upgrade().is_none());
    }
}

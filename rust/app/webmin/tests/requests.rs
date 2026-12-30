//! Exercise the same request parser and session table as the live server.
//! No HTTP stack, persistent settings, board clock or global session state.
use puck_policy::approval::BrowserId;
use puck_policy::dial::browser::{REQUEST_LIMIT, Reject};
use puck_webmin::{
    Account, Answer, Authority, Command, Decision, Incoming, Inspect, Operation, Post, Sessions,
    Setup, Ticket, Work,
};
use std::cell::Cell;
use zeroize::Zeroizing;

const LOGIN: &str = r#"{"password":"correct"}"#;
const LIFETIME: u64 = 15 * 60 * 1000;

#[derive(Default)]
struct Host {
    verified: Cell<usize>,
    issued: u32,
    released: Vec<BrowserId>,
}

fn browser(n: u32) -> BrowserId {
    BrowserId::new([u8::try_from(n).unwrap(); 16])
}

impl Authority for Host {
    fn verify(&self, password: &str) -> bool {
        self.verified.set(self.verified.get() + 1);
        password == "correct"
    }
    fn issue(&mut self) -> Ticket {
        self.issued += 1;
        Ticket::new(
            format!("cookie{}", self.issued),
            browser(self.issued),
            [17, self.issued],
        )
    }
    fn revoke(&mut self, id: BrowserId) {
        self.released.push(id);
    }
}

fn post(name: &str, body: &str) -> Incoming<'static> {
    Post::named(name)
        .receive(body.len(), "application/json; charset=utf-8", |_| {
            Some(Zeroizing::new(body.as_bytes().to_vec()))
        })
        .unwrap()
}

fn get(name: &str) -> Incoming<'static> {
    Incoming::get(name, || panic!("only dial reads a conditional tag"))
}

fn problem<T>(value: Answer<T>, status: u16, message: &str) {
    let Err(error) = value else {
        panic!("expected {status}")
    };
    assert_eq!((error.status, error.message.as_str()), (status, message));
}

fn login(sessions: &mut Sessions, host: &mut Host, cookie: &str, ms: u64) -> String {
    let Decision::SignedIn(id) = sessions
        .authorize(post("login", LOGIN), cookie, ms, host)
        .unwrap()
    else {
        panic!("login should issue one cookie")
    };
    id.into()
}

#[test]
fn admission_checks_length_before_read_and_handles_an_interrupted_body() {
    for (post, length, mime) in [
        (Post::Input, 0, "application/json"),
        (Post::Input, REQUEST_LIMIT + 1, "application/json"),
        (Post::Login, 48 * 1024 + 1, "application/json"),
        (Post::Logout, 2, "text/plain"),
    ] {
        problem(
            post.receive(length, mime, |_| panic!("must not allocate")),
            400,
            "Expected a JSON object.",
        );
    }
    for failed in [None, Some(Zeroizing::new(b"{}".to_vec()))] {
        problem(
            Post::Login.receive(10, "application/json", |_| failed),
            400,
            "Incomplete request.",
        );
    }
    for (post, body) in [
        (Post::Input, &[0xff][..]),
        (Post::Login, b"[]"),
        (Post::Login, b"{"),
    ] {
        problem(
            post.receive(body.len(), "application/json", |_| {
                Some(Zeroizing::new(body.to_vec()))
            }),
            400,
            "Invalid request.",
        );
    }
}

#[test]
fn a_failed_replacement_neither_renews_nor_revokes_the_current_cookie() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let key = login(&mut sessions, &mut host, "", 0);
    problem(
        sessions.authorize(
            post("login", r#"{"password":"wrong"}"#),
            &key,
            1000,
            &mut host,
        ),
        401,
        "Sign-in failed. Check your password and try again.",
    );
    problem(
        sessions.authorize(post("login", LOGIN), &key, 1200, &mut host),
        429,
        "Please wait 1 s before trying again.",
    );
    assert_eq!((host.verified.get(), host.issued), (2, 1));
    assert!(host.released.is_empty());
    problem(
        sessions.authorize(get("state"), &key, LIFETIME, &mut host),
        401,
        "Sign in to Webmin.",
    );
    assert_eq!(host.released, [browser(1)]);
}

#[test]
fn pairing_shares_login_cooldown_and_requires_proof_only_for_grants() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let permit = || post("allow-pairing", r#"{"allow":true,"password":"correct"}"#);
    problem(
        sessions.authorize(permit(), "", 0, &mut host),
        401,
        "Sign in to Webmin.",
    );
    let key = login(&mut sessions, &mut host, "", 1);
    problem(
        sessions.authorize(permit(), &key, 1000, &mut host),
        429,
        "Please wait 1 s before trying again.",
    );
    assert!(matches!(
        sessions.authorize(permit(), &key, 1001, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::Pairing(true))))
    ));
    let deny = post("allow-pairing", r#"{"allow":false}"#);
    assert!(matches!(
        sessions.authorize(deny, &key, 1002, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::Pairing(false))))
    ));
    problem(
        sessions.authorize(post("allow-pairing", "{}"), &key, 1003, &mut host),
        400,
        "Expected a pairing choice.",
    );
    problem(
        sessions.authorize(
            post("allow-pairing", r#"{"allow":true}"#),
            &key,
            2200,
            &mut host,
        ),
        401,
        "Sign-in failed. Check your password and try again.",
    );
    assert_eq!(host.verified.get(), 2);
}

#[test]
fn an_idle_cookie_expires_on_ready_while_an_active_owner_keeps_its_grant() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let first = login(&mut sessions, &mut host, "", 0);
    login(&mut sessions, &mut host, "", 1000);
    login(&mut sessions, &mut host, "", 2000);
    assert!(matches!(
        sessions.authorize(get("state"), &first, LIFETIME - 1, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::State)))
    ));
    assert!(matches!(
        sessions.authorize(get("ready"), &first, LIFETIME + 2000, &mut host),
        Ok(Decision::Ready)
    ));
    assert_eq!(host.released, [browser(3), browser(2)]);
    problem(
        sessions.authorize(get("state"), &first, 2 * LIFETIME - 1, &mut host),
        401,
        "Sign in to Webmin.",
    );
    assert_eq!(host.released.last(), Some(&browser(1)));
}

#[test]
fn seven_logins_replacement_and_logout_release_only_the_affected_owners() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    for i in 0..7 {
        login(&mut sessions, &mut host, "", i * 1000);
    }
    assert_eq!(host.released, [browser(1)]);
    let newest = login(&mut sessions, &mut host, "cookie4", 7000);
    assert_eq!(host.released, [browser(1), browser(4)]);
    assert!(matches!(
        sessions.authorize(post("logout", "{}"), &newest, 7001, &mut host),
        Ok(Decision::SignedOut)
    ));
    for id in ["cookie1", "cookie4", "cookie8"] {
        problem(
            sessions.authorize(post("logout", "{}"), id, 7002, &mut host),
            401,
            "Sign in to Webmin.",
        );
    }
    assert_eq!(host.released, [browser(1), browser(4), browser(8)]);
    assert!(matches!(
        sessions.authorize(get("buttons"), "cookie2", 7003, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::ButtonForm)))
    ));
}

#[test]
fn only_the_issuing_login_can_suppress_a_dial_picture() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let one = login(&mut sessions, &mut host, "", 0);
    let two = login(&mut sessions, &mut host, "", 1000);
    let Decision::Dispatch(ticket, _) = sessions
        .authorize(get("state"), &one, 1001, &mut host)
        .unwrap()
    else {
        panic!()
    };
    let tag = ticket.tag(53);
    for (cookie, owner, expected) in [(&one, browser(1), Some(53)), (&two, browser(2), None)] {
        let request = Incoming::get("dial", || &tag);
        let Decision::Dispatch(ticket, Work::Room(Command::Dial(seen))) = sessions
            .authorize(request, cookie, 1002, &mut host)
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(ticket.owner(), owner);
        assert_eq!(seen, expected);
    }
    let mut fresh = Sessions::default();
    problem(
        fresh.authorize(get("state"), &one, 1003, &mut host),
        401,
        "Sign in to Webmin.",
    );
}

#[test]
fn bad_input_does_not_bypass_authentication_or_lose_duplicate_fields() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let duplicate = || post("input", r#"{"version":"4","follow":true,"follow":false}"#);
    problem(
        sessions.authorize(duplicate(), "", 0, &mut host),
        401,
        "Sign in to Webmin.",
    );
    let id = login(&mut sessions, &mut host, "", 1);
    assert!(matches!(
        sessions.authorize(duplicate(), &id, 2, &mut host),
        Ok(Decision::Dispatch(
            _,
            Work::Room(Command::Input(Err(Reject::Invalid)))
        ))
    ));
    let valid = post("input", r#"{"version":"4","follow":true}"#);
    assert!(matches!(
        sessions.authorize(valid, &id, 3, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::Input(Ok(_)))))
    ));
}

#[test]
fn route_classification_preserves_setup_gates_and_editor_ownership() {
    let mut sessions = Sessions::default();
    let mut host = Host::default();
    let id = login(&mut sessions, &mut host, "", 0);
    for (name, expected) in [
        ("denon-audio", Operation::Inspect(Inspect::DenonAudio)),
        ("scene-inputs", Operation::Inspect(Inspect::SceneInputs)),
        ("picture", Operation::Inspect(Inspect::Picture)),
        (
            "check-links",
            Operation::Setup(Setup::Assistant(Account::CheckLinks)),
        ),
        (
            "assign",
            Operation::Setup(Setup::Assistant(Account::Assign)),
        ),
        ("remote-settings", Operation::Setup(Setup::RemoteSettings)),
        ("unknown", Operation::Setup(Setup::Unknown)),
        ("dial", Operation::Dial),
    ] {
        let Decision::Dispatch(_, Work::Room(Command::Post(action, doc))) = sessions
            .authorize(post(name, r#"{"value":42}"#), &id, 1, &mut host)
            .unwrap()
        else {
            panic!("{name}")
        };
        assert_eq!(action, expected);
        assert_eq!(doc["value"], 42);
    }
    for name in ["buttons", "volume-limit"] {
        assert!(matches!(
            sessions.authorize(post(name, "{}"), &id, 2, &mut host),
            Ok(Decision::Dispatch(
                _,
                Work::Buttons(_) | Work::VolumeLimit(_)
            ))
        ));
    }
    assert!(matches!(
        sessions.authorize(get("login"), &id, 3, &mut host),
        Ok(Decision::Dispatch(_, Work::Room(Command::MissingPage)))
    ));
}

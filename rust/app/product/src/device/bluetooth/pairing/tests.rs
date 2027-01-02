use super::*;
use hid_input::sample;

#[test]
fn local_codes_are_six_digits_or_absent() {
    for method in [
        Method::Display(Secret::new(42)),
        Method::Compare(Secret::new(42)),
    ] {
        assert!(method.digits().unwrap().as_str() == "000042");
    }
    assert!(
        Method::Compare(Secret::new(740_319))
            .digits()
            .unwrap()
            .as_str()
            == "740319"
    );
    assert!(Method::NoCode.digits().is_none());
    assert!(Method::Display(Secret::new(1_000_000)).digits().is_none());
}

fn identity(id: u8) -> Identity {
    Identity {
        kind: 1,
        address: [id; 6],
    }
}

fn peer() -> Peer {
    Peer {
        identity: identity(2),
        token: LinkId::new(7).unwrap(),
        bonded: true,
        encrypted: true,
        central: true,
    }
}

fn found(id: u8, kind: Kind) -> Event {
    Event::Found {
        identity: identity(id),
        kind,
        name: "Twin\nInput".into(),
        nearby: true,
    }
}

fn prompt(method: Method) -> Event {
    Event::Prompt {
        identity: peer().identity,
        token: peer().token,
        method,
    }
}

fn secure(peer: Peer) -> Event {
    Event::Secured {
        peer,
        map: 2,
        descriptor: sample::KEYBOARD.to_vec(),
    }
}

fn choose() -> Pairing {
    let mut p = Pairing::default();
    p.open(0);
    assert!(matches!(
        p.tap(1, 1),
        Some(Request::Scan(1, Kind::Keyboard))
    ));
    assert!(p.receive(1, found(2, Kind::Keyboard), 2));
    assert!(matches!(p.tap(1, 3), Some(Request::Connect(1, id)) if id == peer().identity));
    p
}

fn waiting() -> Pairing {
    let mut p = choose();
    assert!(p.receive(1, prompt(Method::Display(Secret::new(42))), 4));
    assert!(
        matches!(p.tap(1, 5), Some(Request::Approve(1, id, token)) if id == peer().identity && token == peer().token)
    );
    p
}

#[test]
fn identity_resolution_belongs_to_one_approved_link() {
    let old = peer();
    let stable = identity(9);
    let mut p = waiting();
    p.receive(1, Event::Resolved(old.token, old.identity, stable), 7);
    p.receive(
        1,
        secure(Peer {
            identity: stable,
            ..old
        }),
        8,
    );
    assert!(matches!(p.page(), Page::Ready(_)));
    let mut p = waiting();
    p.receive(1, Event::Resolved(old.token, identity(3), stable), 7);
    p.receive(
        1,
        secure(Peer {
            identity: stable,
            ..old
        }),
        8,
    );
    assert!(matches!(p.page(), Page::Failed(_)));
}

#[test]
fn discovery_is_bounded_and_each_tap_uses_the_original_row() {
    let mut p = Pairing::default();
    p.open(0);
    assert!(!p.receive(0, found(1, Kind::Keyboard), 1));
    p.tap(1, 2);
    assert!(!p.receive(1, found(1, Kind::Clicker), 3));
    for id in [1, 2, 3] {
        assert!(p.receive(1, found(id, Kind::Keyboard), 4));
    }
    for id in [3, 2, 1, 4] {
        assert!(!p.receive(1, found(id, Kind::Keyboard), 5));
    }
    let Page::Scan(_, rows) = p.page() else {
        panic!()
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].label, "A  TwinInput  (near)");
    assert_eq!(rows[1].label, "B  TwinInput  (near)");
    assert!(matches!(p.tap(2, 6), Some(Request::Connect(1, id)) if id == identity(2)));
    assert!(!p.receive(1, found(2, Kind::Keyboard), 7));
    assert!(p.receive(
        1,
        Event::Prompt {
            identity: identity(1),
            token: peer().token,
            method: Method::NoCode
        },
        8
    ));
    assert!(matches!(p.page(), Page::Failed(_)));
}

#[test]
fn cancel_and_retry_retire_discovery_prompt_and_security_callbacks() {
    let mut p = waiting();
    assert!(matches!(p.tap(0, 8), Some(Request::Stop)));
    assert!(!p.receive(1, secure(peer()), 9));
    p.open(10);
    p.tap(2, 11);
    assert!(!p.receive(1, found(2, Kind::Clicker), 12));
    assert!(p.receive(2, found(2, Kind::Clicker), 13));
    p.tap(1, 14);
    assert!(!p.receive(1, prompt(Method::NoCode), 15));
    assert!(p.receive(2, prompt(Method::NoCode), 16));
    p.tap(1, 17);
    assert!(!p.receive(1, secure(peer()), 18));
    assert!(p.receive(
        2,
        Event::Secured {
            peer: peer(),
            map: 2,
            descriptor: sample::CLICKER.to_vec()
        },
        19
    ));
    assert!(matches!(p.page(), Page::Ready(_)));
    assert!(p.receive(2, Event::Lost(peer().token), 20));
    assert!(matches!(p.page(), Page::Failed(_)));
}

#[test]
fn confirmation_requires_fresh_facts_for_this_peer_and_token() {
    let mut early = choose();
    early.receive(1, prompt(Method::Compare(Secret::new(12))), 4);
    early.receive(1, secure(peer()), 5);
    assert!(matches!(early.page(), Page::Failed(_)));
    assert!(!matches!(early.tap(1, 6), Some(Request::Approve(..))));
    for wrong in [
        Peer {
            identity: identity(3),
            ..peer()
        },
        Peer {
            token: LinkId::new(8).unwrap(),
            ..peer()
        },
        Peer {
            central: false,
            ..peer()
        },
        Peer {
            encrypted: false,
            ..peer()
        },
        Peer {
            bonded: false,
            ..peer()
        },
    ] {
        let mut p = waiting();
        p.receive(1, secure(wrong), 6);
        assert!(matches!(p.page(), Page::Failed(_)));
    }
    let mut p = waiting();
    p.receive(
        1,
        Event::Secured {
            peer: peer(),
            map: 2,
            descriptor: Vec::new(),
        },
        6,
    );
    assert!(matches!(p.page(), Page::Failed(_)));
    let mut p = waiting();
    assert!(!p.receive(1, Event::Lost(LinkId::new(8).unwrap()), 6));
    p.receive(1, secure(peer()), 7);
    assert!(matches!(p.page(), Page::Ready(_)));
    assert!(p.expire(60_007));
    assert!(matches!(p.page(), Page::Failed(_)));
}

#[test]
fn changed_prompts_and_lost_security_revoke_the_review() {
    let mut p = choose();
    assert!(p.receive(1, Event::Lost(peer().token), 4));
    assert!(matches!(p.page(), Page::Failed(_)));
    let mut p = waiting();
    assert!(p.receive(1, prompt(Method::NoCode), 6));
    assert!(matches!(p.page(), Page::Failed(_)));
    assert!(!p.receive(1, secure(peer()), 7));
    let mut p = waiting();
    p.receive(1, secure(peer()), 6);
    p.receive(
        1,
        secure(Peer {
            encrypted: false,
            ..peer()
        }),
        7,
    );
    assert!(matches!(p.page(), Page::Failed(_)));
}

#[test]
fn failures_and_deadlines_discard_the_prompt() {
    let mut p = choose();
    p.receive(1, prompt(Method::Compare(Secret::new(1_000_000))), 4);
    assert!(matches!(p.page(), Page::Failed(_)));
    p.tap(1, 5);
    p.tap(1, 6);
    assert!(p.receive(2, found(2, Kind::Keyboard), 30_006));
    assert!(matches!(p.page(), Page::Failed("Search timed out")));
    assert!(p.expire(60_006));
    assert!(matches!(p.page(), Page::Closed));
    let mut p = choose();
    p.receive(1, prompt(Method::Compare(Secret::new(123))), 4);
    assert_eq!(p.seconds(59_999), 1);
    assert!(matches!(p.tap(1, 60_004), Some(Request::Stop)));
    assert!(matches!(p.page(), Page::Failed(_)));
    let mut p = waiting();
    p.receive(1, secure(peer()), 60_004);
    assert!(matches!(p.page(), Page::Failed(_)));
    for event in [Event::Rejected(peer().identity), Event::Lost(peer().token)] {
        let mut p = waiting();
        assert!(p.receive(1, event, 7));
        assert!(!p.receive(1, secure(peer()), 8));
        assert!(matches!(p.page(), Page::Failed(_)));
    }
}

use super::Memory;
use crate::{
    Store,
    devices::{
        DEVICES, Devices,
        output::{Candidate, Output, Prompt, Target},
    },
};
use hid_input::{
    Identity,
    media_keys::{LinkId, NEXT, Report},
    output::Handles,
    player::Link,
};

const PHONE: Identity = Identity {
    kind: 1,
    address: [93; 6],
};
const SHIELD: Identity = Identity {
    kind: 1,
    address: [94; 6],
};

struct Adapter {
    trusted: Option<Identity>,
    sent: Vec<(u16, u8)>,
}
impl Link for Adapter {
    fn trusted(&self, handle: u16, peer: Identity) -> bool {
        handle == 7 && self.trusted == Some(peer)
    }
    fn notify(&mut self, handle: u16, attr: u16, value: u8) -> bool {
        assert_eq!(handle, 7);
        self.sent.push((attr, value));
        true
    }
}

fn peer(identity: Identity) -> Candidate {
    Candidate {
        identity,
        handle: 7,
        token: LinkId::new(1).unwrap(),
    }
}
fn open(db: &Memory) -> crate::prelude::Result<Output> {
    Output::open(
        &Devices::open(db)?,
        db,
        Handles {
            value: 12,
            descriptor: 13,
        },
        Some(Handles {
            value: 14,
            descriptor: 15,
        }),
    )
}
fn offer(output: &mut Output, link: &Adapter) -> Prompt {
    let invite = output.begin(Target::Phone, 100).unwrap();
    assert!(output.advertising(60099));
    let prompt = output.review(&invite, peer(PHONE), link, 60099).unwrap();
    assert!(!output.advertising(60099));
    assert!(output.review(&invite, peer(PHONE), link, 60099).is_none());
    prompt
}

#[test]
fn delayed_local_approval_does_not_extend_the_invitation_or_authorize_a_reconnect() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut output = open(&db).unwrap();
    let mut link = Adapter {
        trusted: Some(PHONE),
        sent: vec![],
    };
    let first = output.begin(Target::Phone, 1).unwrap();
    assert!(!output.advertising(60001));
    assert!(output.review(&first, peer(PHONE), &link, 60001).is_none());
    let second = output.begin(Target::Phone, 100).unwrap();
    assert!(output.review(&first, peer(PHONE), &link, 200).is_none());
    assert!(output.review(&second, peer(SHIELD), &link, 201).is_none());
    let expired = offer(&mut output, &link);
    assert!(
        output
            .confirm(expired, &mut devices, &db, peer(PHONE), &link, 60100)
            .is_err()
    );
    let changed = offer(&mut output, &link);
    let next = Candidate {
        token: LinkId::new(2).unwrap(),
        ..peer(PHONE)
    };
    assert!(
        output
            .confirm(changed, &mut devices, &db, next, &link, 60099)
            .is_err()
    );
    let cancelled = offer(&mut output, &link);
    output.cancel();
    assert!(
        output
            .confirm(cancelled, &mut devices, &db, peer(PHONE), &link, 60099)
            .is_err()
    );
    let disconnected = offer(&mut output, &link);
    link.trusted = None;
    assert!(
        output
            .confirm(disconnected, &mut devices, &db, peer(PHONE), &link, 60099)
            .is_err()
    );
    assert!(output.server(Target::Phone).is_none());
    assert!(db.read(DEVICES).unwrap().is_none());
    assert!(link.sent.is_empty());
}

#[test]
fn saved_selection_reopens_without_a_live_output_and_forget_revokes_before_reuse() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut output = open(&db).unwrap();
    let mut link = Adapter {
        trusted: Some(PHONE),
        sent: vec![],
    };
    let stale = offer(&mut output, &link);
    let valid = offer(&mut output, &link);
    assert!(
        output
            .confirm(stale, &mut devices, &db, peer(PHONE), &link, 60099)
            .is_err()
    );
    output
        .confirm(valid, &mut devices, &db, peer(PHONE), &link, 60099)
        .unwrap();
    assert!(
        !String::from_utf8(db.read(DEVICES).unwrap().unwrap())
            .unwrap()
            .contains("93,93")
    );
    let mut output = open(&db).unwrap();
    assert!(output.begin(Target::Shield, 70000).is_none());
    assert!(output.server(Target::Shield).is_none());
    let server = output.server(Target::Phone).unwrap();
    assert_eq!(server.media(), None);
    let c = server.connect(7, true).unwrap();
    assert!(server.subscribe(&mut link, c, 13, &[1, 0]));
    assert!(!server.subscribe(&mut link, c, 15, &[1, 0]));
    assert!(link.sent.is_empty());
    server.security(&mut link, c, true);
    let old = Report {
        link: server.media().unwrap(),
        usage: NEXT,
    };
    assert!(server.send(&mut link, old));
    let expired = output.review_forget(70000).unwrap();
    assert!(
        output
            .forget(expired, &mut devices, &db, &mut link, 130000)
            .is_err()
    );
    assert_eq!(
        output.server(Target::Phone).unwrap().media(),
        Some(old.link)
    );
    let valid = output.review_forget(131000).unwrap();
    assert_eq!(
        output
            .forget(valid, &mut devices, &db, &mut link, 131001)
            .unwrap(),
        PHONE
    );
    assert_eq!(link.sent, [(12, 0), (12, 2), (12, 0)]);
    assert!(open(&db).unwrap().server(Target::Phone).is_none());

    link.trusted = Some(SHIELD);
    let invite = output.begin(Target::Shield, 140000).unwrap();
    let review = output.review(&invite, peer(SHIELD), &link, 140001).unwrap();
    output
        .confirm(review, &mut devices, &db, peer(SHIELD), &link, 140002)
        .unwrap();
    let server = output.server(Target::Shield).unwrap();
    let c = server.connect(7, true).unwrap();
    server.security(&mut link, c, true);
    assert!(server.subscribe(&mut link, c, 13, &[1, 0]));
    assert!(server.subscribe(&mut link, c, 15, &[1, 0]));
    assert!(!server.send(&mut link, old));
    assert_ne!(server.navigation(), None);
    assert_eq!(link.sent[3..], [(12, 0), (14, 0)]);
}

#[test]
fn misplaced_record_cannot_select_a_player_or_replace_another_record() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut output = open(&db).unwrap();
    let mut link = Adapter {
        trusted: Some(PHONE),
        sent: vec![],
    };
    let valid = offer(&mut output, &link);
    output
        .confirm(valid, &mut devices, &db, peer(PHONE), &link, 60099)
        .unwrap();
    db.values.borrow_mut()[0].1 = "selected-input/v1".into();
    assert!(open(&db).is_err());
    let review = output.review_forget(61000).unwrap();
    assert!(
        output
            .forget(review, &mut devices, &db, &mut link, 61001)
            .is_err()
    );
    assert!(
        output
            .server(Target::Phone)
            .unwrap()
            .connect(7, true)
            .is_none()
    );
    assert!(open(&db).is_err());
}

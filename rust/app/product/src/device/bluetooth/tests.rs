use super::*;
use hid_input::{
    Identity,
    media_keys::{NEXT, PREVIOUS},
    sample,
};
use puck_profiles::{Record, Secret, devices::input::Kind};
use std::cell::{Cell, RefCell};

// Distinct opaque handles keep an uncommitted seal from changing a prior selection.
#[derive(Default)]
pub(crate) struct Memory {
    record: RefCell<Option<Vec<u8>>>,
    choices: RefCell<Vec<(String, String)>>,
    fail_write: Cell<bool>,
}

impl Store for Memory {
    fn read(&self, _: Record) -> Result<Option<Vec<u8>>, String> {
        Ok(self.record.borrow().clone())
    }
    fn replace(&self, _: Record, bytes: Option<&[u8]>) -> Result<(), String> {
        if self.fail_write.get() {
            return Err("Fixture write refused".into());
        }
        self.record.replace(bytes.map(<[u8]>::to_vec));
        Ok(())
    }
    fn seal(&self, _: &str, context: &str, secret: &str) -> Result<String, String> {
        let mut entries = self.choices.borrow_mut();
        let index = entries.len();
        entries.push((context.into(), secret.into()));
        Ok(index.to_string())
    }
    fn open(
        &self,
        _: &str,
        context: &str,
        record: &str,
        limit: usize,
    ) -> Result<Secret<String>, String> {
        let index = record.parse::<usize>().unwrap();
        let entries = self.choices.borrow();
        let (owner, value) = &entries[index];
        assert_eq!(owner, context);
        assert!(value.len() <= limit);
        Ok(Secret::new(value.clone()))
    }
}

const MAP: u8 = 2;
fn peer(id: u16) -> Peer {
    Peer {
        token: LinkId::new(id).unwrap(),
        identity: Identity {
            kind: 1,
            address: [44; 6],
        },
        bonded: true,
        encrypted: true,
        central: true,
    }
}

fn selected(kind: Kind) -> Memory {
    let store = Memory::default();
    let mut saved = Devices::open(&store).unwrap();
    let mut input = Input::default();
    let p = peer(1);
    let descriptor = match kind {
        Kind::Keyboard => sample::KEYBOARD,
        Kind::Clicker => sample::CLICKER,
    };
    let prompt = input
        .begin(p.identity, kind, p, MAP, descriptor, 0)
        .unwrap();
    let action = if matches!(kind, Kind::Clicker) {
        let id = u16::from(sample::CLICKER_ID);
        assert_eq!(input.report(p, MAP, id, &[0], 1), None);
        assert_eq!(
            input.report(p, MAP, id, &[sample::PREVIOUS], 2),
            Some(Event::Learned(PREVIOUS))
        );
        Some(NEXT)
    } else {
        input.report(p, MAP, 0, &[0; 8], 1);
        input.report(p, MAP, 0, &[0, 0, 4, 0, 0, 0, 0, 0], 2);
        None
    };
    input
        .confirm(prompt, &mut saved, &store, p, action, 3)
        .unwrap();
    store
}

#[test]
fn only_the_selected_keyboard_can_send_fresh_edges() {
    let db = selected(Kind::Keyboard);
    let saved = Devices::open(&db).unwrap();
    let mut link = InputLink::default();
    let p = peer(2);
    for rejected in [
        Peer {
            identity: Identity {
                kind: 0,
                ..p.identity
            },
            ..p
        },
        Peer {
            central: false,
            ..p
        },
        Peer { bonded: false, ..p },
        Peer {
            encrypted: false,
            ..p
        },
    ] {
        assert!(
            !link
                .attach(&saved, &db, rejected, MAP, sample::KEYBOARD)
                .unwrap()
        );
    }
    assert!(
        !link
            .attach(&saved, &db, p, MAP + 1, sample::KEYBOARD)
            .unwrap()
    );
    assert!(link.attach(&saved, &db, p, MAP, sample::KEYBOARD).unwrap());
    let right = [0, 0, 0x4f, 0, 0, 0, 0, 0];
    let chord = [3, 0, 0x0b, 0, 0, 0, 0, 0];
    let ambiguous = [3, 0, 0x0b, 0x0c, 0, 0, 0, 0];
    assert_eq!(link.report(p, MAP, 0, &right, 4, true), None);
    assert_eq!(link.report(p, MAP, 0, &[0; 8], 5, true), None);
    assert_eq!(link.report(p, MAP, 256, &right, 6, true), None);
    assert_eq!(link.report(p, MAP + 1, 0, &right, 7, true), None);
    assert_eq!(
        link.report(p, MAP, 0, &right, 8, true),
        Some(Edge::Dial(Action::Usage(0x4f)))
    );
    assert_eq!(link.report(p, MAP, 0, &right, 9, true), None);
    assert_eq!(
        link.report(p, MAP, 0, &[0; 8], 10, true),
        Some(Edge::Release)
    );
    assert_eq!(link.report(p, MAP, 0, &chord, 11, false), None);
    assert_eq!(link.report(p, MAP, 0, &chord, 12, true), None);
    assert_eq!(link.report(p, MAP, 0, &ambiguous, 13, true), None);
    assert_eq!(link.report(p, MAP, 0, &chord, 14, true), None);
    assert_eq!(link.report(p, MAP, 0, &[0; 8], 15, true), None);
    assert_eq!(
        link.report(p, MAP, 0, &chord, 16, true),
        Some(Edge::Dial(Action::Shortcut(
            Trigger::named("h", Modifiers::CtrlShift).unwrap()
        )))
    );
    assert_eq!(link.stop(), None);
}

#[test]
fn failed_erase_blocks_reconnect_until_retry_and_releases_only_once() {
    let db = selected(Kind::Clicker);
    let mut saved = Devices::open(&db).unwrap();
    let mut link = InputLink::default();
    let p = peer(7);
    assert!(link.attach(&saved, &db, p, MAP, sample::CLICKER).unwrap());
    let id = sample::CLICKER_ID.into();
    link.report(p, MAP, id, &[0], 10, true);
    assert_eq!(
        link.report(p, MAP, id, &[sample::PREVIOUS], 11, true),
        Some(Edge::Media(NEXT))
    );
    db.fail_write.set(true);
    let mut count = 0;
    assert!(link.forget(&mut saved, &db, || count += 1).is_err());
    assert_eq!(count, 1);
    assert!(link.revoked());
    assert_eq!(link.report(p, MAP, id, &[0], 12, true), None);
    assert!(
        !link
            .attach(&saved, &db, peer(8), MAP, sample::CLICKER)
            .unwrap()
    );
    db.fail_write.set(false);
    link.forget(&mut saved, &db, || count += 1).unwrap();
    assert_eq!(count, 1);
    assert!(!link.revoked());
    assert_eq!(saved.pending_unbond(&db).unwrap(), Some(p.identity));
    assert!(
        !link
            .attach(&saved, &db, peer(9), MAP, sample::CLICKER)
            .unwrap()
    );
}

#[test]
fn clicker_release_belongs_to_the_original_link() {
    let db = selected(Kind::Clicker);
    let mut saved = Devices::open(&db).unwrap();
    let mut link = InputLink::default();
    let click = |link: &mut InputLink, p, enabled| {
        link.report(
            p,
            MAP,
            sample::CLICKER_ID.into(),
            &[sample::PREVIOUS],
            10,
            enabled,
        )
    };
    for id in [2, 3] {
        let p = peer(id);
        assert!(link.attach(&saved, &db, p, MAP, sample::CLICKER).unwrap());
        assert_eq!(click(&mut link, p, true), None);
        assert_eq!(
            link.report(p, MAP, sample::CLICKER_ID.into(), &[0], 9, true),
            None
        );
        assert_eq!(click(&mut link, p, true), Some(Edge::Media(NEXT)));
        assert_eq!(link.disconnect(peer(id - 1).token), None);
        assert_eq!(click(&mut link, p, true), None);
        if id == 3 {
            assert_eq!(
                click(
                    &mut link,
                    Peer {
                        encrypted: false,
                        ..p
                    },
                    false
                ),
                Some(Edge::Release)
            );
        } else {
            assert_eq!(link.disconnect(p.token), Some(Edge::Release));
        }
        assert_eq!(link.disconnect(p.token), None);
    }
    Input::default().forget(&mut saved, &db, || {}).unwrap();
    assert!(
        !link
            .attach(
                &Devices::open(&db).unwrap(),
                &db,
                peer(4),
                MAP,
                sample::CLICKER
            )
            .unwrap()
    );
}

#[test]
fn sleep_while_held_requires_a_new_attachment_and_its_own_neutral() {
    let db = selected(Kind::Keyboard);
    let saved = Devices::open(&db).unwrap();
    let mut link = InputLink::default();
    let attach = |link: &mut InputLink, id| {
        link.attach(&saved, &db, peer(id), MAP, sample::KEYBOARD)
            .unwrap()
    };
    let right = [0, 0, 79, 0, 0, 0, 0, 0];
    let neutral = [0; 8];
    assert!(attach(&mut link, 1));
    link.report(peer(1), MAP, 0, &neutral, 1, true);
    assert_eq!(
        link.report(peer(1), MAP, 0, &right, 2, true),
        Some(Edge::Dial(Action::Usage(79)))
    );
    assert_eq!(link.stop(), Some(Edge::Release));
    assert_eq!(link.stop(), None);
    assert!(!attach(&mut link, 1));
    assert!(attach(&mut link, 2));
    assert_eq!(link.disconnect(peer(1).token), None);
    assert_eq!(link.report(peer(1), MAP, 0, &neutral, 90000, true), None);
    assert_eq!(link.report(peer(2), MAP, 0, &right, 90001, true), None);
    assert_eq!(link.report(peer(2), MAP, 0, &neutral, 90002, true), None);
    assert_eq!(
        link.report(peer(2), MAP, 0, &right, 90003, true),
        Some(Edge::Dial(Action::Usage(79)))
    );
}

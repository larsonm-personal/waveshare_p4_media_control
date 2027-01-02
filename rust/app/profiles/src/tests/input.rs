use super::Memory;
use crate::{
    Store,
    devices::{
        DEVICES, Devices,
        input::{Binding, Input, Kind},
    },
    reset,
};
use hid_input::{
    Identity,
    host::{Event, Peer},
    media_keys::{LinkId, NEXT, PREVIOUS},
    sample,
};
use std::cell::Cell;

const ID: Identity = Identity {
    kind: 1,
    address: [87; 6],
};
const MAP: u8 = 2;

fn peer(token: u16) -> Peer {
    Peer {
        token: LinkId::new(token).unwrap(),
        identity: ID,
        central: true,
        encrypted: true,
        bonded: true,
    }
}
fn click(input: &mut Input, p: Peer, value: u8) -> Option<Event> {
    input.report(p, MAP, u16::from(sample::CLICKER_ID), &[value], 105)
}
fn learn(input: &mut Input, p: Peer) -> crate::devices::input::Prompt {
    let prompt = input
        .begin(ID, Kind::Clicker, p, MAP, sample::CLICKER, 100)
        .unwrap();
    assert_eq!(click(input, p, sample::PREVIOUS), None);
    assert_eq!(click(input, p, 0), None);
    assert_eq!(
        click(input, p, sample::PREVIOUS),
        Some(Event::Learned(PREVIOUS))
    );
    assert_eq!(click(input, p, 0), None);
    assert_eq!(click(input, p, sample::NEXT), None);
    prompt
}

#[test]
fn one_binding_survives_reboot_but_no_live_peer_or_key_state_does() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let old = peer(1);
    let old_prompt = learn(&mut input, old);
    input.stop();
    let prompt = learn(&mut input, old);
    assert!(
        input
            .confirm(old_prompt, &mut devices, &db, old, Some(PREVIOUS), 150)
            .is_err()
    );
    assert!(db.read(DEVICES).unwrap().is_none());
    input
        .confirm(prompt, &mut devices, &db, old, Some(NEXT), 200)
        .unwrap();
    let record = String::from_utf8(db.read(DEVICES).unwrap().unwrap()).unwrap();
    assert!(record.contains("sealed:"));
    assert!(!record.contains("87") && !record.contains("Clicker"));

    let p = peer(2);
    let mut input = Input::default();
    let mut devices = Devices::open(&db).unwrap();
    let connect = |input: &mut Input, p, map, descriptor| {
        input.attach(&devices, &db, p, map, descriptor).unwrap()
    };
    assert!(!connect(
        &mut input,
        Peer {
            identity: Identity { kind: 0, ..ID },
            ..p
        },
        MAP,
        sample::CLICKER
    ));
    assert!(!connect(
        &mut input,
        Peer { bonded: false, ..p },
        MAP,
        sample::CLICKER
    ));
    assert!(!connect(&mut input, p, 0, sample::CLICKER));
    assert!(!connect(&mut input, p, MAP, sample::KEYBOARD));
    assert!(connect(&mut input, p, MAP, sample::CLICKER));
    assert_eq!(click(&mut input, p, sample::PREVIOUS), None);
    assert_eq!(click(&mut input, p, 0), None);
    assert_eq!(click(&mut input, old, sample::PREVIOUS), None);
    assert_eq!(click(&mut input, p, sample::NEXT), None);
    assert_eq!(click(&mut input, p, 0), None);
    assert_eq!(
        click(&mut input, p, sample::PREVIOUS),
        Some(Event::Media(NEXT))
    );
    assert_eq!(input.disconnect(old.token), None);
    let releases = Cell::new(0);
    input
        .forget(&mut devices, &db, || releases.set(releases.get() + 1))
        .unwrap();
    assert_eq!(releases.get(), 1);
    assert_eq!(input.disconnect(p.token), None);
    assert_eq!(click(&mut input, p, sample::PREVIOUS), None);
    assert!(
        !input
            .attach(&Devices::open(&db).unwrap(), &db, p, MAP, sample::CLICKER)
            .unwrap()
    );
}

#[test]
fn cancelled_late_or_untrusted_tests_cannot_replace_the_keyboard() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let p = peer(1);
    let prompt = input
        .begin(ID, Kind::Keyboard, p, MAP, sample::KEYBOARD, 0)
        .unwrap();
    let right = [0, 0, 0x4f, 0, 0, 0, 0, 0];
    assert_eq!(input.report(p, MAP, 0, &[0; 8], 1), None);
    assert_eq!(input.report(p, MAP, 0, &right, 2), None);
    input
        .confirm(prompt, &mut devices, &db, p, None, 5)
        .unwrap();
    let saved = db.read(DEVICES).unwrap();
    for stopped in [
        "cancel",
        "disconnect",
        "lost trust",
        "expired",
        "new token",
        "bad action",
        "wrong role",
    ] {
        let prompt = learn(&mut input, p);
        let mut current = p;
        let mut action = Some(NEXT);
        let mut now = 200;
        match stopped {
            "cancel" => assert_eq!(input.stop(), None),
            "disconnect" => assert_eq!(input.disconnect(p.token), None),
            "lost trust" => assert_eq!(
                click(
                    &mut input,
                    Peer {
                        encrypted: false,
                        ..p
                    },
                    0
                ),
                None
            ),
            "expired" => now = 60_100,
            "new token" => current = peer(2),
            "bad action" => action = Some(0xe9),
            "wrong role" => current.central = false,
            _ => unreachable!(),
        }
        assert!(
            input
                .confirm(prompt, &mut devices, &db, current, action, now)
                .is_err(),
            "{stopped}"
        );
        assert_eq!(db.read(DEVICES).unwrap(), saved);
    }
    assert!(
        input
            .attach(&devices, &db, p, MAP, sample::KEYBOARD)
            .unwrap()
    );
    assert_eq!(input.report(p, MAP, 0, &right, 301), None);
    assert_eq!(input.report(p, MAP, 0, &[0; 8], 302), None);
    assert_eq!(
        input.report(p, MAP, 0, &right, 303),
        Some(Event::Plain(0x4f))
    );
    assert_eq!(input.disconnect(p.token), Some(Event::Release));
    assert_eq!(input.disconnect(p.token), None);
}

#[test]
fn a_key_test_is_mandatory_and_a_failed_replacement_preserves_the_old_selection() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let p = peer(1);
    let held = [0, 0, 4, 0, 0, 0, 0, 0];
    let begin = |input: &mut Input| {
        input
            .begin(ID, Kind::Keyboard, p, MAP, sample::KEYBOARD, 0)
            .unwrap()
    };
    let first = begin(&mut input);
    assert_eq!(input.report(p, MAP, 0, &held, 1), None);
    assert!(!input.keyboard_tested());
    assert!(input.confirm(first, &mut devices, &db, p, None, 5).is_err());
    let second = begin(&mut input);
    input.report(p, MAP, 0, &[0; 8], 1);
    input.report(peer(2), MAP, 0, &held, 2);
    assert!(!input.keyboard_tested());
    assert_eq!(input.report(p, MAP, 0, &held, 3), None);
    assert!(input.keyboard_tested());
    input
        .confirm(second, &mut devices, &db, p, None, 5)
        .unwrap();
    let clicker = Peer {
        identity: Identity {
            kind: 1,
            address: [32; 6],
        },
        ..peer(2)
    };
    for failed in [true, false] {
        let prompt = input
            .begin(
                clicker.identity,
                Kind::Clicker,
                clicker,
                MAP,
                sample::CLICKER,
                100,
            )
            .unwrap();
        click(&mut input, clicker, 0);
        click(&mut input, clicker, sample::PREVIOUS);
        db.reject_write.set(failed);
        assert_eq!(
            input
                .confirm(prompt, &mut devices, &db, clicker, Some(NEXT), 110)
                .is_err(),
            failed
        );
        db.reject_write.set(false);
        devices = Devices::open(&db).unwrap();
        if failed {
            assert_eq!(devices.input_binding(&db).unwrap(), Some(Binding::Keyboard));
            assert_eq!(devices.pending_unbond(&db).unwrap(), None);
            assert!(
                input
                    .attach(&devices, &db, p, MAP, sample::KEYBOARD)
                    .unwrap()
            );
            input.stop();
        }
    }
    assert_eq!(devices.pending_unbond(&db).unwrap(), Some(ID));
    assert!(devices.confirm_unbond(&db, clicker.identity).is_err());
    assert!(
        !input
            .attach(&devices, &db, p, MAP, sample::KEYBOARD)
            .unwrap()
    );
    devices.confirm_unbond(&db, ID).unwrap();
    devices.change_clicker(&db, PREVIOUS).unwrap();
    assert!(devices.change_clicker(&db, 0xe9).is_err());
    assert_eq!(
        Devices::open(&db).unwrap().input_binding(&db).unwrap(),
        Some(Binding::Clicker {
            button: PREVIOUS,
            action: PREVIOUS
        })
    );
    input.forget(&mut devices, &db, || {}).unwrap();
    let mut devices = Devices::open(&db).unwrap();
    assert_eq!(devices.input_binding(&db).unwrap(), None);
    assert_eq!(devices.pending_unbond(&db).unwrap(), Some(clicker.identity));
    assert!(
        !input
            .attach(&devices, &db, clicker, MAP, sample::CLICKER)
            .unwrap()
    );
    devices.confirm_unbond(&db, clicker.identity).unwrap();
    assert_eq!(devices.pending_unbond(&db).unwrap(), None);
}

#[test]
fn a_damaged_or_misplaced_record_never_authorizes_a_peer_and_reset_removes_it() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let p = peer(1);
    let prompt = learn(&mut input, p);
    input
        .confirm(prompt, &mut devices, &db, p, Some(NEXT), 200)
        .unwrap();
    db.values.borrow_mut()[0].1 = "some other credential".into();
    assert!(
        input
            .attach(&devices, &db, p, MAP, sample::CLICKER)
            .is_err()
    );
    reset::request(&db).unwrap();
    reset::resume(&db, |key| db.replace(key, None), |_| Ok(()))
        .unwrap()
        .unwrap()
        .complete(&db)
        .unwrap();
    assert!(
        !input
            .attach(&Devices::open(&db).unwrap(), &db, p, MAP, sample::CLICKER)
            .unwrap()
    );
}

#[test]
fn split_keyboard_waits_for_all_keys_up_at_setup_and_each_attachment() {
    const MODS: u16 = 1;
    const KEYS: u16 = 2;
    const ENTER: u8 = 0x28;
    const RIGHT: u8 = 0x4f;

    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let setup = peer(1);
    let prompt = input
        .begin(ID, Kind::Keyboard, setup, MAP, sample::SPLIT_KEYBOARD, 0)
        .unwrap();
    // The modifier report is idle, but the pairing key is still down.
    assert_eq!(input.report(setup, MAP, MODS, &[0], 1), None);
    assert_eq!(input.report(setup, MAP, KEYS, &[ENTER], 2), None);
    assert!(!input.keyboard_tested());
    assert_eq!(input.report(setup, MAP, KEYS, &[0], 3), None);
    assert_eq!(input.report(setup, MAP, KEYS, &[RIGHT], 4), None);
    assert!(input.keyboard_tested());
    input
        .confirm(prompt, &mut devices, &db, setup, None, 5)
        .unwrap();

    let devices = Devices::open(&db).unwrap();
    let mut input = Input::default();
    let first = peer(2);
    assert!(
        input
            .attach(&devices, &db, first, MAP, sample::SPLIT_KEYBOARD)
            .unwrap()
    );
    // Reports from setup, another collection or a truncated notification
    // cannot fill in the missing modifiers on this connection.
    assert_eq!(input.report(first, MAP, KEYS, &[0], 6), None);
    assert_eq!(input.report(setup, MAP, MODS, &[0], 7), None);
    assert_eq!(input.report(first, MAP, 3, &[0], 8), None);
    assert_eq!(input.report(first, MAP, MODS, &[], 9), None);
    assert_eq!(input.report(first, MAP, KEYS, &[RIGHT], 10), None);
    assert_eq!(input.report(first, MAP, MODS, &[0], 11), None);
    assert_eq!(input.report(first, MAP, KEYS, &[0], 12), None);
    assert_eq!(
        input.report(first, MAP, KEYS, &[RIGHT], 13),
        Some(Event::Plain(RIGHT))
    );
    assert_eq!(input.disconnect(first.token), Some(Event::Release));
    assert_eq!(input.disconnect(first.token), None);

    let next = peer(3);
    assert!(
        input
            .attach(&devices, &db, next, MAP, sample::SPLIT_KEYBOARD)
            .unwrap()
    );
    assert_eq!(input.report(next, MAP, MODS, &[0], 14), None);
    assert_eq!(input.report(next, MAP, KEYS, &[RIGHT], 15), None);
    assert_eq!(input.report(next, MAP, KEYS, &[0], 16), None);
    assert_eq!(input.report(next, MAP, MODS, &[1], 17), None);
    assert!(matches!(input.report(next, MAP, KEYS, &[4], 18),
        Some(Event::Shortcut(k)) if k.ctrl && k.usage == 4));
    assert_eq!(input.report(next, MAP, KEYS, &[4], 19), None);
}

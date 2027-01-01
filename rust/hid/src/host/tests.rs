use super::*;
use crate::sample;
use media_keys::{NEXT, PLAY_PAUSE, PREVIOUS};

const SELECTED: Identity = Identity {
    kind: 1,
    address: [5; 6],
};
const BINDING: Mode = Mode::Clicker {
    button: PREVIOUS,
    action: PLAY_PAUSE,
};
const REPORT: u16 = sample::CLICKER_ID as u16;
fn peer() -> Peer {
    Peer {
        token: LinkId::new(9).unwrap(),
        identity: SELECTED,
        central: true,
        encrypted: true,
        bonded: true,
    }
}

#[test]
fn only_a_selected_input_can_open_or_continue_sending() {
    let p = peer();
    for wrong in [
        Peer {
            central: false,
            ..p
        },
        Peer {
            encrypted: false,
            ..p
        },
        Peer { bonded: false, ..p },
        Peer {
            identity: Identity {
                kind: 0,
                ..SELECTED
            },
            ..p
        },
        Peer {
            identity: Identity {
                address: [9; 6],
                ..SELECTED
            },
            ..p
        },
    ] {
        assert!(Host::open(SELECTED, BINDING, wrong, 1, sample::CLICKER).is_none());
        let mut host = Host::open(SELECTED, BINDING, p, 1, sample::CLICKER).unwrap();
        assert_eq!(host.input(p, 1, REPORT, &[0]), None);
        assert_eq!(
            host.input(p, 1, REPORT, &[sample::PREVIOUS]),
            Some(Event::Media(PLAY_PAUSE))
        );
        assert_eq!(host.input(wrong, 2, REPORT, &[0]), Some(Event::Release));
        assert_eq!(host.close(p.token), None);
        assert_eq!(host.input(p, 1, REPORT, &[0]), None);
        assert_eq!(host.input(p, 1, REPORT, &[sample::PREVIOUS]), None);
    }
}

#[test]
fn testing_a_key_consumes_the_press_and_ignores_other_maps() {
    let p = peer();
    let mut learn = Host::open(SELECTED, Mode::Learn, p, 2, sample::CLICKER).unwrap();
    for (map, id, data) in [
        (2, REPORT, sample::PREVIOUS), // already held at connect
        (1, REPORT, 0),
        (2, 0x100 + REPORT, 0),
        (2, 2, 0),
        (2, REPORT, sample::NEXT),
        (2, REPORT, 0),
        (2, REPORT, sample::VOLUME),
        (2, 2, 7),
        (2, REPORT, sample::NEXT | sample::PREVIOUS),
        (2, REPORT, sample::NEXT),
        (2, REPORT, 0),
    ] {
        assert_eq!(learn.input(p, map, id, &[data]), None);
    }
    assert_eq!(
        learn.input(p, 2, REPORT, &[sample::PREVIOUS]),
        Some(Event::Learned(PREVIOUS))
    );
    assert_eq!(learn.input(p, 2, REPORT, &[0]), None);
    assert_eq!(learn.input(p, 2, REPORT, &[sample::NEXT]), None);
    for mode in [
        Mode::Clicker {
            button: 0xe9,
            action: NEXT,
        },
        Mode::Clicker {
            button: NEXT,
            action: UP,
        },
    ] {
        assert!(Host::open(SELECTED, mode, p, 0, sample::CLICKER).is_none());
    }
    assert!(Host::open(SELECTED, BINDING, p, 0, sample::KEYBOARD).is_none());
}

#[test]
fn retired_token_and_repeats_cannot_change_a_new_binding() {
    let p = peer();
    let stale = Peer {
        token: LinkId::new(8).unwrap(),
        ..p
    };
    let mut h = Host::open(SELECTED, BINDING, p, 0, sample::CLICKER).unwrap();
    let down = [sample::PREVIOUS];
    assert_eq!(h.input(stale, 0, REPORT, &[0]), None);
    assert_eq!(h.input(p, 0, REPORT, &down), None);
    assert_eq!(h.input(p, 0, REPORT, &[0]), None);
    assert_eq!(h.input(p, 0, REPORT, &[sample::NEXT]), None);
    assert_eq!(h.input(p, 0, REPORT, &[0]), None);
    assert_eq!(h.input(p, 0, REPORT, &down), Some(Event::Media(PLAY_PAUSE)));
    assert_eq!(h.close(stale.token), None);
    assert_eq!(h.input(stale, 0, REPORT, &[0]), None);
    assert_eq!(h.input(p, 0, REPORT, &down), None);
    assert_eq!(h.input(p, 0, REPORT, &[0]), Some(Event::Release));
    assert_eq!(h.input(p, 0, REPORT, &[0]), None);
    assert_eq!(h.input(p, 0, REPORT, &down), Some(Event::Media(PLAY_PAUSE)));
    assert_eq!(h.close(p.token), Some(Event::Release));
    assert_eq!(h.close(p.token), None);
}

#[test]
fn passkey_and_modified_held_key_do_not_run_a_shortcut() {
    let p = peer();
    let mut h = Host::open(SELECTED, Mode::Keyboard, p, 0, sample::KEYBOARD).unwrap();
    let key = |flags, usage| [flags, 0, usage, 0, 0, 0, 0, 0];
    assert_eq!(h.input(p, 0, 0, &key(0, 0x28)), None);
    assert_eq!(h.input(p, 0, 0, &key(1, 4)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0x4f)), Some(Event::Plain(0x4f)));
    assert_eq!(h.input(p, 0, 0, &key(1, 0x4f)), Some(Event::Release));
    assert_eq!(h.input(p, 0, 0, &key(1, 0x4f)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0)), None);
    assert!(matches!(h.input(p,0,0,&key(1,4)),Some(Event::Shortcut(k)) if k.ctrl && k.usage==4));
    assert_eq!(h.input(p, 0, 0, &key(1, 4)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0x4f)), Some(Event::Plain(0x4f)));
    assert_eq!(h.close(p.token), Some(Event::Release));
    assert_eq!(h.input(p, 0, 0, &key(0, 0)), None);
    assert_eq!(h.input(p, 0, 0, &key(0, 0x4f)), None);
}

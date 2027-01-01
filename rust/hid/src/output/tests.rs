use super::*;
use crate::media_keys::{NEXT, RIGHT, UP};

const PHONE: Identity = Identity {
    kind: 1,
    address: [7; 6],
};
const SHIELD: Identity = Identity {
    kind: 1,
    address: [8; 6],
};
const MUSIC: Handles = Handles {
    value: 42,
    descriptor: 47,
};
const ARROWS: Handles = Handles {
    value: 43,
    descriptor: 49,
};

#[derive(Default)]
struct Adapter {
    trusted: Option<Identity>,
    fail: bool,
    writes: Vec<(u16, u8)>,
}

impl Link for Adapter {
    fn trusted(&self, handle: u16, peer: Identity) -> bool {
        handle == 0 && self.trusted == Some(peer)
    }
    fn notify(&mut self, handle: u16, attr: u16, value: u8) -> bool {
        assert_eq!(handle, 0);
        self.writes.push((attr, value));
        !self.fail
    }
}

fn press(link: LinkId) -> Report {
    Report { link, usage: NEXT }
}

#[test]
fn forget_and_reselect_on_one_server_never_reuses_the_old_destination() {
    let mut server = Server::unselected(MUSIC, Some(ARROWS)).unwrap();
    assert!(server.connect(0, true).is_none());
    let mut link = Adapter {
        trusted: Some(SHIELD),
        ..Adapter::default()
    };
    server.select(SHIELD);
    let c = server.connect(0, true).unwrap();
    server.security(&mut link, c, true);
    assert!(server.subscribe(&mut link, c, ARROWS.descriptor, &[1, 0]));
    let arrow = server.navigation().unwrap();
    server.retire(&mut link);
    assert_eq!(server.navigation(), None);
    assert!(server.connect(0, true).is_none());

    link.trusted = Some(PHONE);
    server.select_media_only(PHONE);
    let phone = server.connect(0, true).unwrap();
    server.security(&mut link, phone, true);
    assert!(!server.subscribe(&mut link, c, MUSIC.descriptor, &[1, 0]));
    assert!(!server.subscribe(&mut link, phone, ARROWS.descriptor, &[1, 0]));
    assert!(server.subscribe(&mut link, phone, MUSIC.descriptor, &[1, 0]));
    assert_ne!(server.media(), Some(arrow));
    assert!(!server.send(&mut link, press(arrow)));
    assert_eq!(link.writes, [(ARROWS.value, 0), (MUSIC.value, 0)]);
}

#[test]
fn only_a_bonded_peripheral_and_its_subscribed_input_receive_keys() {
    assert!(Server::new(PHONE, MUSIC, Some(MUSIC)).is_none());
    assert!(
        Server::new(
            PHONE,
            MUSIC,
            Some(Handles {
                value: MUSIC.descriptor,
                ..ARROWS
            })
        )
        .is_none()
    );
    assert!(
        Server::new(
            PHONE,
            Handles {
                descriptor: 0,
                ..MUSIC
            },
            None
        )
        .is_none()
    );
    let mut server = Server::new(PHONE, MUSIC, None).unwrap();
    let mut link = Adapter::default();
    assert!(server.connect(13, false).is_none());
    let conn = server.connect(0, true).unwrap();
    assert!(server.connect(7, true).is_none());
    assert!(!server.subscribe(&mut link, conn, MUSIC.value, &[1, 0]));
    assert!(!server.subscribe(&mut link, conn, ARROWS.descriptor, &[1, 0]));
    for data in [
        &[][..],
        &[1],
        &[2, 0],
        &[3, 0],
        &[1, 1],
        &[0, 1],
        &[1, 0, 0],
    ] {
        assert!(!server.subscribe(&mut link, conn, MUSIC.descriptor, data));
    }
    assert!(server.subscribe(&mut link, conn, MUSIC.descriptor, &[1, 0]));
    link.trusted = Some(SHIELD);
    server.security(&mut link, conn, true);
    assert_eq!(server.media(), None);
    link.trusted = Some(PHONE);
    server.security(&mut link, conn, false);
    assert!(link.writes.is_empty());
    server.security(&mut link, conn, true);
    let key = press(server.media().unwrap());
    assert!(server.subscribe(&mut link, conn, MUSIC.descriptor, &[1, 0]));
    assert!(server.send(&mut link, key));
    assert_eq!(server.navigation(), None);
    assert_eq!(link.writes, [(42, 0), (42, 2)]);
    link.trusted = None;
    assert!(!server.send(&mut link, key));
    assert_eq!(server.media(), None);
    assert_eq!(link.writes.len(), 2);
}

#[test]
fn resubscription_cannot_replay_an_old_key_or_retire_the_other_report() {
    let mut server = Server::new(SHIELD, MUSIC, Some(ARROWS)).unwrap();
    let mut link = Adapter {
        trusted: Some(SHIELD),
        ..Default::default()
    };
    let c = server.connect(0, true).unwrap();
    server.security(&mut link, c, true);
    server.subscribe(&mut link, c, ARROWS.descriptor, &[1, 0]);
    server.subscribe(&mut link, c, MUSIC.descriptor, &[1, 0]);
    let arrow = Report {
        link: server.navigation().unwrap(),
        usage: u16::from(RIGHT),
    };
    let old = press(server.media().unwrap());
    assert_ne!(arrow.link, old.link);
    assert!(server.send(&mut link, arrow));
    server.subscribe(&mut link, c, MUSIC.descriptor, &[0, 0]);
    assert_eq!(server.media(), None);
    server.subscribe(&mut link, c, MUSIC.descriptor, &[1, 0]);
    assert_ne!(server.media(), Some(old.link));
    assert!(!server.send(&mut link, old));
    assert!(server.send(&mut link, Report { usage: UP, ..arrow }));
    assert_eq!(
        link.writes,
        [(43, 0), (42, 0), (43, RIGHT), (42, 0), (43, 0)]
    );
}

#[test]
fn failure_congestion_and_security_loss_allow_only_a_new_neutral() {
    let mut server = Server::new(PHONE, MUSIC, None).unwrap();
    let mut link = Adapter {
        trusted: Some(PHONE),
        ..Default::default()
    };
    let c = server.connect(0, true).unwrap();
    server.security(&mut link, c, true);
    server.subscribe(&mut link, c, MUSIC.descriptor, &[1, 0]);
    for fault in 0..3 {
        let old = press(server.media().unwrap());
        assert!(server.send(&mut link, old));
        match fault {
            0 => server.congestion(&mut link, c, true),
            1 => server.security(&mut link, c, false),
            _ => {
                link.fail = true;
                assert!(!server.send(&mut link, Report { usage: UP, ..old }));
                link.fail = false;
            }
        }
        assert_eq!(server.media(), None);
        let count = link.writes.len();
        assert!(!server.send(&mut link, old));
        server.congestion(&mut link, c, false);
        server.security(&mut link, c, true);
        assert_ne!(server.media(), Some(old.link));
        assert!(!server.send(&mut link, old));
        assert_eq!(&link.writes[count..], &[(42, 0)]);
    }
}

#[test]
fn late_events_cannot_reach_another_player_on_the_same_handle() {
    let mut server = Server::new(PHONE, MUSIC, None).unwrap();
    let mut link = Adapter {
        trusted: Some(PHONE),
        ..Default::default()
    };
    let a = server.connect(0, true).unwrap();
    server.security(&mut link, a, true);
    server.subscribe(&mut link, a, MUSIC.descriptor, &[1, 0]);
    let previous = press(server.media().unwrap());
    server.select(SHIELD);
    let b = server.connect(0, true).unwrap();
    link.trusted = Some(SHIELD);
    server.security(&mut link, a, true);
    assert!(!server.subscribe(&mut link, a, MUSIC.descriptor, &[1, 0]));
    server.subscribe(&mut link, b, MUSIC.descriptor, &[1, 0]);
    assert_eq!(server.media(), None);
    server.security(&mut link, b, true);
    server.disconnect(a);
    server.congestion(&mut link, a, true);
    assert!(!server.send(&mut link, previous));
    let new = press(server.media().unwrap());
    assert!(server.send(&mut link, new));
    server.disconnect(b);
    assert!(!server.send(&mut link, new));
    assert_eq!(link.writes, [(42, 0), (42, 0), (42, 2)]);
    server.serial = u16::MAX;
    assert!(server.connect(0, true).is_none());
}

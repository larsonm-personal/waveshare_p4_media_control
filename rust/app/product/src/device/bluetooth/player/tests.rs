use super::super::tests::Memory;
use super::*;
use hid_input::media_keys::NEXT;
use puck_profiles::Secret;

#[derive(Default)]
struct Adapter {
    visible: Option<u32>,
    live: Option<Candidate>,
    trusted: bool,
    drop_one: bool,
    refuse: bool,
    sent: Vec<(u16, u8)>,
}

impl Link for Adapter {
    fn trusted(&self, handle: u16, peer: Identity) -> bool {
        self.trusted
            && self
                .live
                .is_some_and(|p| p.identity == peer && p.handle == handle)
    }
    fn notify(&mut self, handle: u16, attribute: u16, value: u8) -> bool {
        assert_eq!(handle, 5);
        self.sent.push((attribute, value));
        !std::mem::take(&mut self.drop_one)
    }
}
impl Radio for Adapter {
    fn advertise(&mut self, epoch: u32, _: Target) -> bool {
        self.visible = Some(epoch);
        true
    }
    fn stop_advertising(&mut self) {
        self.visible = None;
    }
    fn approve(&mut self, peer: Candidate) -> bool {
        self.live == Some(peer)
    }
    fn current(&self) -> Option<Candidate> {
        self.live
    }
    fn cancel(&mut self) {
        self.live = None;
        self.visible = None;
        self.trusted = false;
    }
    fn remove(&mut self, _: Identity) -> bool {
        self.cancel();
        !self.refuse
    }
}

fn peer(token: u16) -> Candidate {
    Candidate {
        token: LinkId::new(token).unwrap(),
        identity: Identity {
            kind: 1,
            address: [93; 6],
        },
        handle: 5,
    }
}
fn load(devices: &Devices, store: &Memory) -> Player {
    Player::load(
        devices,
        store,
        Handles {
            value: 21,
            descriptor: 22,
        },
        Handles {
            value: 23,
            descriptor: 24,
        },
    )
    .unwrap()
}
fn pair(p: &mut Player, radio: &mut Adapter, db: &Memory, devices: &mut Devices, button: usize) {
    p.open(10);
    p.tap(button, devices, db, radio, 12);
    let epoch = radio.visible.unwrap();
    let a = peer(1);
    radio.live = Some(a);
    assert!(p.receive(
        Event::Challenge(epoch, a, Method::Compare(Secret::new(42))),
        radio,
        30
    ));
    assert!(radio.visible.is_none());
    p.tap(1, devices, db, radio, 40);
    radio.trusted = true;
    assert!(p.receive(Event::Secured(a), radio, 50));
    assert!(p.target().is_none());
    assert!(p.tap(1, devices, db, radio, 60));
    assert!(radio.sent.is_empty());
    assert_eq!(p.channels().unwrap().status, Status::Blocked);
}

#[test]
fn deadlines_and_cancellation_cover_the_whole_invitation() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    let mut radio = Adapter::default();
    p.open(0);
    assert!(radio.visible.is_none());
    p.tap(1, &mut devices, &db, &mut radio, 10);
    assert_eq!(p.seconds(10), 60);
    let a = peer(1);
    radio.live = Some(a);
    assert!(p.receive(Event::Challenge(1, a, Method::NoCode), &mut radio, 60_009));
    p.tap(1, &mut devices, &db, &mut radio, 60_010);
    assert!(matches!(p.page(), Page::Failed(_)));
    assert!(radio.live.is_none());
    p.tap(0, &mut devices, &db, &mut radio, 61_000);
    p.open(62_000);
    p.tap(2, &mut devices, &db, &mut radio, 62_001);
    radio.live = Some(a);
    assert!(!p.receive(Event::Challenge(1, a, Method::NoCode), &mut radio, 62_002));
    assert!(p.receive(Event::Challenge(2, a, Method::NoCode), &mut radio, 62_003));
    p.tap(0, &mut devices, &db, &mut radio, 62_004);
    assert!(!p.receive(Event::Secured(a), &mut radio, 62_005));
    assert!(load(&devices, &db).target().is_none());
}

#[test]
fn phone_requires_a_matching_secure_link_and_a_successful_neutral() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    let mut r = Adapter::default();
    pair(&mut p, &mut r, &db, &mut devices, 1);
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    assert_eq!(p.channels().unwrap().status, Status::Selected);
    let a = peer(2);
    let other = Candidate {
        identity: Identity {
            kind: 1,
            address: [94; 6],
        },
        ..a
    };
    r.live = Some(other);
    assert!(!p.receive(Event::Connected(other, true), &mut r, 100));
    r.live = Some(a);
    r.trusted = false;
    assert!(!p.receive(Event::Connected(a, false), &mut r, 101));
    assert!(p.receive(Event::Connected(a, true), &mut r, 102));
    let write = |handle, data| Event::Descriptor(a.token, handle, data);
    for event in [
        write(21, [1, 0]),
        write(22, [2, 0]),
        write(22, [1, 1]),
        write(24, [1, 0]),
    ] {
        assert!(!p.receive(event, &mut r, 103));
    }
    assert!(p.receive(write(22, [1, 0]), &mut r, 104));
    p.receive(Event::Security(a.token, true), &mut r, 105);
    assert!(r.sent.is_empty());
    r.trusted = true;
    r.drop_one = true;
    p.receive(Event::Security(a.token, true), &mut r, 106);
    assert_eq!(p.channels().unwrap().status, Status::Blocked);
    p.receive(write(22, [1, 0]), &mut r, 107);
    let old = p.channels().unwrap().media.unwrap();
    assert_eq!(p.channels().unwrap().navigation, None);
    p.receive(Event::Congestion(a.token, true), &mut r, 108);
    assert_eq!(p.channels().unwrap().media, None);
    p.receive(Event::Congestion(a.token, false), &mut r, 109);
    assert_ne!(p.channels().unwrap().media, Some(old));
    assert!(!p.send(
        &mut r,
        Target::Phone,
        Report {
            link: old,
            usage: NEXT
        }
    ));
    assert!(p.receive(Event::Lost(a.token), &mut r, 110));
    assert_eq!(p.channels().unwrap().status, Status::Disconnected);
    let b = peer(3);
    r.live = Some(b);
    p.receive(Event::Connected(b, true), &mut r, 111);
    assert!(!p.receive(write(22, [1, 0]), &mut r, 112));
    p.receive(Event::Security(b.token, true), &mut r, 113);
    assert_eq!(p.channels().unwrap().media, None);
    assert_eq!(r.sent, [(21, 0); 3]);
    p.open(120);
    p.tap(2, &mut devices, &db, &mut r, 121);
    r.refuse = true;
    assert!(!p.tap(1, &mut devices, &db, &mut r, 122));
    assert!(p.target() == Some(Target::Phone));
    assert!(r.visible.is_none());
}

#[test]
fn handle_reuse_before_the_disconnect_callback_cannot_prime_the_replacement() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    let mut r = Adapter::default();
    pair(&mut p, &mut r, &db, &mut devices, 2);
    r.live = Some(peer(2));
    assert!(!p.receive(Event::Descriptor(peer(1).token, 22, [1, 0]), &mut r, 61));
    assert_eq!(p.channels().unwrap().status, Status::Disconnected);
    assert!(r.sent.is_empty());
    assert!(p.receive(Event::Connected(peer(2), true), &mut r, 62));
    p.receive(Event::Security(peer(2).token, true), &mut r, 63);
    assert!(r.sent.is_empty());
    p.receive(Event::Descriptor(peer(2).token, 22, [1, 0]), &mut r, 64);
    let report = Report {
        link: p.channels().unwrap().media.unwrap(),
        usage: NEXT,
    };
    r.drop_one = true;
    assert!(!p.send(&mut r, Target::Shield, report));
    assert_eq!(p.channels().unwrap().status, Status::Blocked);
    assert!(!p.send(&mut r, Target::Shield, report));
    assert_eq!(r.sent, [(21, 0), (21, 2)]);
}

#[test]
fn lost_encryption_during_local_review_retires_the_prompt() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    let mut r = Adapter::default();
    p.open(1);
    p.tap(1, &mut devices, &db, &mut r, 2);
    let a = peer(1);
    r.live = Some(a);
    p.receive(Event::Challenge(1, a, Method::NoCode), &mut r, 3);
    p.tap(1, &mut devices, &db, &mut r, 4);
    r.trusted = true;
    p.receive(Event::Secured(a), &mut r, 5);
    assert!(matches!(p.page(), Page::Review(..)));
    r.trusted = false;
    p.receive(Event::Security(a.token, false), &mut r, 6);
    assert!(matches!(p.page(), Page::Failed(_)));
    r.trusted = true;
    assert!(!p.tap(1, &mut devices, &db, &mut r, 7));
    assert!(load(&devices, &db).target().is_none());
}

#[test]
fn shield_channels_change_independently_and_forget_retires_both() {
    let db = Memory::default();
    let mut devices = Devices::open(&db).unwrap();
    let mut p = load(&devices, &db);
    let mut r = Adapter::default();
    pair(&mut p, &mut r, &db, &mut devices, 2);
    let id = peer(1).token;
    for handle in [22, 24] {
        assert!(p.receive(Event::Descriptor(id, handle, [1, 0]), &mut r, 61));
    }
    let before = p.channels().unwrap();
    assert!(before.navigation.is_some());
    let old = before.media.unwrap();
    for enabled in [0, 1] {
        p.receive(Event::Descriptor(id, 22, [enabled, 0]), &mut r, 62);
        assert_eq!(before.navigation, p.channels().unwrap().navigation);
    }
    assert!(!p.send(
        &mut r,
        Target::Shield,
        Report {
            link: old,
            usage: NEXT
        }
    ));
    assert_eq!(r.sent, [(21, 0), (23, 0), (21, 0)]);
    p.tap(2, &mut devices, &db, &mut r, 63);
    assert!(p.tap(1, &mut devices, &db, &mut r, 64));
    assert!(p.channels().is_none());
    assert!(!p.receive(Event::Descriptor(id, 22, [1, 0]), &mut r, 65));
    assert!(load(&Devices::open(&db).unwrap(), &db).target().is_none());
    assert_eq!(r.sent.len(), 3);
}

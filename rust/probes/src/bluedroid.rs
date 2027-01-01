//! ESP-IDF event delivery and notification arguments with the board's
//! Bluedroid SDK. The test owns fake peers. It never starts the radio.
use hid_input::{
    Identity, MEDIA_ID, NAVIGATION_ID,
    host::{Event, Host, Mode, Peer},
    media_keys::{self, LinkId, Navigation, Router},
    output::{Connection, Handles, Server},
    player::{Event as Output, Link, Player},
    sample,
};
use std::{ffi::c_void, sync::Mutex};

type Handle = *mut c_void;
unsafe extern "C" {
    fn media_blue_link_check();
    fn media_blue_events(owner: Handle);
    fn media_blue_report(owner: Handle, map: u8, id: u16, value: *mut u8, length: u16);
    fn media_blue_send(interface_id: u8, connection: u16, attribute: u16, value: u8) -> bool;
}

const INPUT: Identity = Identity {
    kind: 1,
    address: [1; 6],
};
const PLAYER: Identity = Identity {
    kind: 1,
    address: [2; 6],
};
const CONNECTION: u16 = 0;
const INTERFACE: u8 = 3;
const MAP: u8 = 2;

struct Receiver {
    host: Host,
    peer: Peer,
    event: Option<Event>,
    delivered: bool,
}
impl Receiver {
    fn new(mode: Mode, descriptor: &[u8], token: u16) -> Self {
        let peer = Peer {
            token: LinkId::new(token).unwrap(),
            identity: INPUT,
            central: true,
            bonded: true,
            encrypted: true,
        };
        Self {
            host: Host::open(INPUT, mode, peer, MAP, descriptor).unwrap(),
            peer,
            event: None,
            delivered: false,
        }
    }
    fn report(&mut self, map: u8, id: u16, data: &mut [u8]) -> Option<Event> {
        self.delivered = false;
        // SAFETY: The local loop is drained synchronously on this same
        // task and deleted before either borrowed pointer goes out of scope.
        unsafe {
            media_blue_report(
                std::ptr::from_mut(self).cast(),
                map,
                id,
                data.as_mut_ptr(),
                data.len().try_into().unwrap(),
            )
        };
        assert!(self.delivered);
        self.event.take()
    }
    fn click(&mut self, buttons: u8) -> Option<Event> {
        self.report(MAP, sample::CLICKER_ID.into(), &mut [buttons])
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_blue_receive(
    owner: Handle,
    map: u8,
    id: u16,
    value: *const u8,
    length: u16,
) {
    // SAFETY: Only the synchronous SDK handler above reaches here. It
    // borrows this Receiver and the report for exactly one callback.
    let receiver = unsafe { &mut *owner.cast::<Receiver>() };
    // SAFETY: The producer supplies a valid slice for the whole callback.
    let data = unsafe { std::slice::from_raw_parts(value, length.into()) };
    assert!(!receiver.delivered);
    receiver.event = receiver.host.input(receiver.peer, map, id, data);
    receiver.delivered = true;
}

type Packet = (u8, u16, u16, u8);
static PACKETS: Mutex<Vec<Packet>> = Mutex::new(Vec::new());

#[unsafe(no_mangle)]
extern "C" fn media_blue_sent(interface_id: u8, connection: u16, attribute: u16, value: u8) {
    PACKETS
        .lock()
        .unwrap()
        .push((interface_id, connection, attribute, value));
}

struct Radio;
impl Link for Radio {
    fn trusted(&self, connection: u16, peer: Identity) -> bool {
        connection == CONNECTION && peer == PLAYER
    }
    fn notify(&mut self, connection: u16, attribute: u16, value: u8) -> bool {
        // SAFETY: The adapter passes a bounded one-byte notification
        // to the SDK call site. The test linker captures it before HCI.
        unsafe { media_blue_send(INTERFACE, connection, attribute, value) }
    }
}

fn output(token: u16, attribute: u16, kind: u8) -> Player {
    let mut player = Player::new(
        LinkId::new(token).unwrap(),
        CONNECTION,
        attribute,
        PLAYER,
        kind,
    );
    player.event(
        &mut Radio,
        Output::Subscribe {
            handle: CONNECTION,
            attribute,
            enabled: true,
        },
    );
    player
}

fn clicker_and_phone() {
    let mut input = Receiver::new(
        Mode::Clicker {
            button: media_keys::PREVIOUS,
            action: media_keys::NEXT,
        },
        sample::CLICKER,
        7,
    );
    let mut phone = output(4, 42, MEDIA_ID);
    let mut route = Router::default();
    route.route(phone.ready());
    assert_eq!(input.click(sample::PREVIOUS), None);
    assert_eq!(input.click(0), None);
    assert_eq!(input.report(0, 7, &mut [sample::PREVIOUS]), None);
    assert_eq!(input.report(MAP, 263, &mut [sample::PREVIOUS]), None);
    assert_eq!(input.click(sample::VOLUME), None);
    let Some(Event::Media(key)) = input.click(sample::PREVIOUS) else {
        panic!("missing press")
    };
    let press = route.keypad(key).unwrap();
    assert!(phone.media(&mut Radio, press));
    assert_eq!(input.click(sample::PREVIOUS), None);
    assert_eq!(input.host.close(input.peer.token), Some(Event::Release));
    assert!(phone.media(&mut Radio, route.keypad(media_keys::UP).unwrap()));
    assert_eq!(input.click(sample::PREVIOUS), None);
    assert_eq!(
        *PACKETS.lock().unwrap(),
        [
            (INTERFACE, 0, 42, 0),
            (INTERFACE, 0, 42, 2),
            (INTERFACE, 0, 42, 0)
        ]
    );
    PACKETS.lock().unwrap().clear();
}

fn keyboard_and_player() {
    let mut player = output(10, 53, NAVIGATION_ID);
    let mut keys = Receiver::new(Mode::Keyboard, sample::KEYBOARD, 11);
    let mut nav = Navigation::default();
    nav.route(player.ready());
    let mut right = [0, 0, 0x4f, 0, 0, 0, 0, 0];
    assert_eq!(keys.report(MAP, 0, &mut right), None);
    assert_eq!(keys.report(MAP, 0, &mut [0; 8]), None);
    assert_eq!(keys.report(MAP, 0, &mut right), Some(Event::Plain(0x4f)));
    let press = nav.press(media_keys::RIGHT, 1).unwrap();
    assert!(player.navigation(&mut Radio, press));
    player.event(&mut Radio, Output::Disconnect(CONNECTION));
    assert_eq!(player.ready(), None);
    assert!(!player.navigation(&mut Radio, nav.route(None).unwrap()));
    // The new subscription reuses the SDK connection ID. Only neutral
    // is allowed. The previous press and a held key must not cross over.
    let mut next = output(12, 53, NAVIGATION_ID);
    nav.route(next.ready());
    assert!(!next.navigation(&mut Radio, press));
    assert_eq!(keys.report(MAP, 0, &mut right), None);
    assert_eq!(nav.tick(2000), None);
    assert_eq!(
        *PACKETS.lock().unwrap(),
        [
            (INTERFACE, 0, 53, 0),
            (INTERFACE, 0, 53, media_keys::RIGHT),
            (INTERFACE, 0, 53, 0)
        ]
    );
}

struct Sink {
    server: Server,
    current: Option<Connection>,
    pending: Option<media_keys::Report>,
    writes: u8,
}

impl Sink {
    fn session(&self, handle: u16) -> Option<Connection> {
        self.current.filter(|c| c.handle == handle)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_blue_connected(owner: Handle, handle: u16, peripheral: bool) {
    // SAFETY: media_blue_events calls synchronously with the unique Sink.
    let s = unsafe { &mut *owner.cast::<Sink>() };
    if let Some(connection) = s.server.connect(handle, peripheral) {
        assert_eq!(handle, CONNECTION);
        s.current = Some(connection);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_blue_written(owner: Handle, handle: u16, attr: u16, lo: u8, hi: u8) {
    // SAFETY: media_blue_events calls synchronously with the unique Sink.
    let s = unsafe { &mut *owner.cast::<Sink>() };
    let c = s.session(handle).unwrap();
    assert!(s.server.subscribe(&mut Radio, c, attr, &[lo, hi]));
    assert!(s.server.navigation().is_none());
    if s.writes == 0 {
        // CCC first. The fixture resolves the player after this write.
        assert!(s.server.media().is_none());
        s.server.security(&mut Radio, c, true);
        let key = media_keys::Report {
            link: s.server.media().unwrap(),
            usage: media_keys::PLAY_PAUSE,
        };
        assert!(s.server.send(&mut Radio, key));
        s.pending = Some(key);
    } else {
        assert_eq!(s.server.media().is_some(), lo == 1);
        assert!(!s.server.send(&mut Radio, s.pending.unwrap()));
    }
    s.writes += 1;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_blue_congested(owner: Handle, handle: u16, blocked: bool) {
    // SAFETY: media_blue_events calls synchronously with the unique Sink.
    let s = unsafe { &mut *owner.cast::<Sink>() };
    let c = s.session(handle).unwrap();
    s.server.congestion(&mut Radio, c, blocked);
    assert_eq!(s.server.media().is_some(), !blocked);
    assert!(!s.server.send(&mut Radio, s.pending.unwrap()));
    if let Some(link) = s.server.media() {
        s.pending = Some(media_keys::Report {
            link,
            usage: media_keys::NEXT,
        });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn media_blue_disconnected(owner: Handle, handle: u16) {
    // SAFETY: media_blue_events calls synchronously with the unique Sink.
    let s = unsafe { &mut *owner.cast::<Sink>() };
    if let Some(c) = s.session(handle) {
        s.server.disconnect(c);
        s.current = None;
    } else {
        assert!(s.server.media().is_some());
    }
}

fn gatt_subscriptions() {
    PACKETS.lock().unwrap().clear();
    let mut sink = Sink {
        server: Server::new(
            PLAYER,
            Handles {
                value: 42,
                descriptor: 47,
            },
            Some(Handles {
                value: 53,
                descriptor: 51,
            }),
        )
        .unwrap(),
        current: None,
        pending: None,
        writes: 0,
    };
    // SAFETY: The adapter borrows the sink only for these synchronous
    // callbacks and retains neither the sink nor any notification bytes.
    unsafe { media_blue_events(std::ptr::from_mut(&mut sink).cast()) };
    assert!(sink.current.is_none());
    assert_eq!(sink.writes, 3);
    assert!(sink.server.media().is_none());
    assert_eq!(
        *PACKETS.lock().unwrap(),
        [
            (INTERFACE, 0, 42, 0),
            (INTERFACE, 0, 42, 1),
            (INTERFACE, 0, 42, 0),
            (INTERFACE, 0, 42, 0)
        ]
    );
    println!("Bluedroid subscription and congestion checks passed");
}

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    // SAFETY: The fixture takes function addresses without calling them.
    unsafe { media_blue_link_check() };
    clicker_and_phone();
    keyboard_and_player();
    gatt_subscriptions();
    println!("Bluedroid HID offline check passed");
}

//! Synthetic NimBLE links. Exercise the real SDK service and the Rust
//! report routing without starting the host task or attaching a controller.
mod sdk;
use hid_input::{
    Clicker, Keyboard, MEDIA_ID, NAVIGATION_ID, REPORT_MAP,
    media_keys::{self, LinkId, Navigation, Report, Router, payload},
    player::{Event, Identity, Player},
    sample,
};
use sdk::{Device, Notification, last};

const PHONE: u16 = 0;
const CLICKER: u16 = 7;
const SHIELD: u16 = 9;
const PHONE_ID: Identity = Identity {
    kind: 1,
    address: [1, 2, 3, 4, 5, 0xc0],
};
const CLICKER_ID: Identity = Identity {
    kind: 1,
    address: [6, 7, 8, 9, 0, 0xc0],
};
const SHIELD_ID: Identity = Identity {
    kind: 1,
    address: [6, 5, 4, 3, 2, 0xc0],
};

fn subscription(handle: u16, attribute: u16, enabled: bool) -> Event {
    Event::Subscribe {
        handle,
        attribute,
        enabled,
    }
}
#[track_caller]
fn sent(count: u32, handle: u16, attribute: u16, value: u8) {
    assert_eq!(
        last(),
        Notification {
            count,
            handle,
            attribute,
            value
        }
    );
}

fn input_reports(data: &[u8]) {
    let mut clicker = Clicker::default();
    assert!(clicker.open(data));
    let mut keys = Router::default();
    keys.route(LinkId::new(1));
    let key = clicker.input(MEDIA_ID, &[1]).unwrap();
    assert_eq!(key, media_keys::PLAY_PAUSE);
    assert_eq!(clicker.input(MEDIA_ID, &[1]), None);
    let down = keys.keypad(key).unwrap();
    let release = keys.route(LinkId::new(2)).unwrap();
    let up = clicker.input(MEDIA_ID, &[0]).unwrap();
    assert_eq!(up, media_keys::UP);
    assert_eq!(keys.keypad(up), None);
    assert!(!keys.down());
    assert_eq!((down.link.get(), payload(down.usage)), (1, 1));
    assert_eq!((release.link.get(), payload(release.usage)), (1, 0));
    println!("HID mapped GATT press, repeat and release across player switch");
    assert!(clicker.open(sample::CLICKER));
    assert_eq!(clicker.input(sample::CLICKER_ID, &[sample::VOLUME]), None);
    assert_eq!(
        clicker.input(sample::CLICKER_ID, &[sample::PLAY_PAUSE]),
        Some(media_keys::PLAY_PAUSE)
    );
    assert_eq!(
        clicker.input(sample::CLICKER_ID, &[0]),
        Some(media_keys::UP)
    );
    println!("HID alternate clicker layout matched, volume ignored");
}

fn player(device: &mut Device, input: u16, clicker_first: bool) {
    if clicker_first {
        device.connect(CLICKER, CLICKER_ID, false);
    }
    device.connect(PHONE, PHONE_ID, true);
    let mut phone = Player::new(LinkId::new(1).unwrap(), PHONE, input, PHONE_ID, MEDIA_ID);
    let subscribed = subscription(PHONE, input, true);
    let start = last().count;
    // Restored subscriptions can arrive before link encryption.
    device.encrypt(PHONE, false);
    phone.event(device, subscribed);
    assert_eq!(phone.ready(), None);
    assert_eq!(last().count, start);
    device.encrypt(PHONE, true);
    phone.event(
        device,
        Event::Encryption {
            handle: PHONE,
            ok: true,
        },
    );
    assert_eq!(phone.ready(), LinkId::new(1));
    sent(start + 1, PHONE, input, 0);
    if !clicker_first {
        device.connect(CLICKER, CLICKER_ID, false);
    }

    let mut keys = Router::default();
    keys.route(phone.ready());
    assert!(phone.media(device, keys.keypad(media_keys::PLAY_PAUSE).unwrap()));
    sent(start + 2, PHONE, input, 1);
    phone.event(device, subscription(CLICKER, input, true));
    phone.event(device, subscription(PHONE, input + 1, false));
    phone.event(device, subscribed);
    sent(start + 2, PHONE, input, 1);
    if clicker_first {
        // The reconnected phone has the same GAP handle but a new token.
        device.disconnect(PHONE);
        phone.event(device, Event::Disconnect(PHONE));
        assert_eq!(phone.ready(), None);
        assert!(!phone.media(device, keys.route(None).unwrap()));
        device.connect(PHONE, PHONE_ID, true);
        let mut next = Player::new(LinkId::new(2).unwrap(), PHONE, input, PHONE_ID, MEDIA_ID);
        next.event(device, subscribed);
        keys.route(next.ready());
        assert_eq!(next.ready(), LinkId::new(2));
        sent(start + 3, PHONE, input, 0);
        assert_eq!(keys.keypad(media_keys::PLAY_PAUSE), None);
        assert_eq!(keys.keypad(media_keys::UP), None);
        assert!(!next.media(
            device,
            Report {
                link: LinkId::new(1).unwrap(),
                usage: media_keys::NEXT
            }
        ));
        sent(start + 3, PHONE, input, 0);
        next.event(device, subscription(PHONE, input, false));
        assert_eq!(next.ready(), None);
        assert!(!next.media(
            device,
            Report {
                link: LinkId::new(2).unwrap(),
                usage: media_keys::NEXT
            }
        ));
        device.disconnect(PHONE);
        next.event(device, Event::Disconnect(PHONE));
        device.disconnect(CLICKER);
    } else {
        // The phone stays connected when the clicker leaves mid-press.
        device.disconnect(CLICKER);
        phone.event(device, Event::Disconnect(CLICKER));
        assert!(phone.media(device, keys.keypad(media_keys::UP).unwrap()));
        sent(start + 3, PHONE, input, 0);
        let [press, release] = keys.tap(media_keys::NEXT).unwrap();
        assert!(phone.media(device, press));
        sent(start + 4, PHONE, input, 2);
        assert!(phone.media(device, release));
        sent(start + 5, PHONE, input, 0);
        device.disconnect(PHONE);
        phone.event(device, Event::Disconnect(PHONE));
    }
}

fn navigation(device: &mut Device, media_handle: u16, nav_handle: u16) {
    device.connect(PHONE, PHONE_ID, true);
    device.connect(SHIELD, SHIELD_ID, true);
    device.connect(CLICKER, CLICKER_ID, false);
    let mut nav = Player::new(
        LinkId::new(3).unwrap(),
        SHIELD,
        nav_handle,
        SHIELD_ID,
        NAVIGATION_ID,
    );
    let mut media = Player::new(
        LinkId::new(3).unwrap(),
        SHIELD,
        media_handle,
        SHIELD_ID,
        MEDIA_ID,
    );
    let start = last().count;
    nav.event(device, subscription(PHONE, nav_handle, true));
    nav.event(device, subscription(CLICKER, nav_handle, true));
    nav.event(device, subscription(SHIELD, media_handle, true));
    assert_eq!(nav.ready(), None);
    assert_eq!(last().count, start);
    nav.event(device, subscription(SHIELD, nav_handle, true));
    sent(start + 1, SHIELD, nav_handle, 0);
    assert!(!nav.media(
        device,
        Report {
            link: LinkId::new(3).unwrap(),
            usage: media_keys::NEXT
        }
    ));
    media.event(device, subscription(SHIELD, media_handle, true));
    assert_eq!(media.ready(), LinkId::new(3));
    sent(start + 2, SHIELD, media_handle, 0);

    let mut keyboard = Keyboard::default();
    assert!(keyboard.open(sample::KEYBOARD));
    let key = keyboard.input(0, &[0, 0, 0x4f, 0, 0, 0, 0, 0]).unwrap();
    assert_eq!(key.usage, 0x4f);
    let mut keys = Navigation::default();
    keys.route(nav.ready());
    let press = keys.press(media_keys::RIGHT, 0).unwrap();
    for usage in [0x101, 3, 0x80] {
        assert!(!nav.navigation(device, Report { usage, ..press }));
    }
    assert!(!media.navigation(device, press));
    assert!(nav.navigation(device, press));
    sent(start + 3, SHIELD, nav_handle, 8);
    device.disconnect(CLICKER);
    keyboard.close();
    assert!(nav.navigation(device, keys.release().unwrap()));
    sent(start + 4, SHIELD, nav_handle, 0);
    let held = keys.press(media_keys::LEFT, 50).unwrap();
    assert!(nav.navigation(device, held));
    sent(start + 5, SHIELD, nav_handle, 4);
    device.disconnect(SHIELD);
    nav.event(device, Event::Disconnect(SHIELD));
    assert_eq!(nav.ready(), None);
    assert!(!nav.navigation(device, keys.route(None).unwrap()));
    device.connect(SHIELD, SHIELD_ID, true);
    let mut next = Player::new(
        LinkId::new(4).unwrap(),
        SHIELD,
        nav_handle,
        SHIELD_ID,
        NAVIGATION_ID,
    );
    next.event(device, subscription(SHIELD, nav_handle, true));
    keys.route(next.ready());
    sent(start + 6, SHIELD, nav_handle, 0);
    assert!(!next.navigation(device, held));
    assert_eq!(keys.tick(2000), None);
    assert_eq!(keys.release(), None);
    let mut count = start + 6;
    for button in [media_keys::SELECT, media_keys::BACK, media_keys::HOME] {
        assert!(next.navigation(device, keys.press(button, 2100).unwrap()));
        sent(count + 1, SHIELD, nav_handle, button);
        assert!(next.navigation(device, keys.release().unwrap()));
        sent(count + 2, SHIELD, nav_handle, 0);
        count += 2;
    }
    device.disconnect(SHIELD);
    device.disconnect(PHONE);
}

fn links(device: &mut Device, first: u16) {
    device.connect(PHONE, PHONE_ID, true);
    let nav = device.sample(NAVIGATION_ID);
    let media = device.sample(MEDIA_ID);
    let input = media.attribute;
    assert_eq!((nav.handle, media.handle), (PHONE, PHONE));
    assert_ne!(input, nav.attribute);
    assert!(first == input || first == nav.attribute);
    println!(
        "HID report handles: media {input}, navigation {}",
        nav.attribute
    );
    device.connect(CLICKER, CLICKER_ID, false);
    let after = device.sample(MEDIA_ID);
    assert_eq!(after.attribute, input);
    println!(
        "HID SDK phone then clicker: report target {}",
        if after.handle == PHONE {
            "phone"
        } else {
            "clicker"
        }
    );
    device.disconnect(CLICKER);
    println!(
        "HID SDK clicker left: device {}",
        if device.connected() {
            "connected"
        } else {
            "disconnected"
        }
    );
    device.disconnect(PHONE);

    device.connect(CLICKER, CLICKER_ID, false);
    device.connect(PHONE, PHONE_ID, true);
    let after = device.sample(MEDIA_ID);
    assert_eq!((after.attribute, after.handle), (input, PHONE));
    println!("HID SDK clicker then phone: report target phone");
    for (token, handle) in [(1, PHONE), (2, CLICKER)] {
        let mut wrong = Player::new(
            LinkId::new(token).unwrap(),
            handle,
            input,
            CLICKER_ID,
            MEDIA_ID,
        );
        wrong.event(device, subscription(handle, input, true));
        assert_eq!(wrong.ready(), None);
    }
    assert_eq!(last(), after);
    println!("HID ignored wrong identity and central link");
    device.disconnect(PHONE);
    device.disconnect(CLICKER);
    player(device, input, false);
    println!("HID player phone first: held key released to phone after clicker loss");
    player(device, input, true);
    println!("HID player clicker first: neutral only on phone reconnect, no replay");
    navigation(device, input, nav.attribute);
    println!("HID Shield navigation: distinct subscription, release and reconnect passed");
}

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    // Ask ESP-IDF to independently identify every sample report.
    assert_eq!(sdk::parse(REPORT_MAP), [(1, 12, 1), (2, 12, 1)]);
    assert_eq!(
        sdk::parse(sample::CLICKER),
        [(sample::CLICKER_ID, 12, 1), (2, 7, 1)]
    );
    assert_eq!(sdk::parse(sample::KEYBOARD), [(0, 7, 8)]);
    assert_eq!(
        sdk::parse(sample::BITMAP),
        [(sample::BITMAP_ID, 7, 14), (7, 12, 1)]
    );
    println!("HID Consumer Control reports 1 and 2, one byte each");
    let mut device = Device::start();
    println!("HID host initialized");
    assert!(!device.connected());
    println!("HID device initialized, disconnected");
    let (first, data) = device.map();
    assert_eq!(data, REPORT_MAP);
    println!("HID local GATT report map matched");
    input_reports(&data);
    links(&mut device, first);
    println!("HID offline check passed");
}

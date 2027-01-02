// Exercise callback decoding and the actual board adapters together. These
// tests own separate role queues and do not require an SDK or a clock.
fn inject(output: bool, token: u16, tag: u32, value: u32, data: &[u8]) {
    // SAFETY: data stays alive until the synchronous callback has copied it.
    unsafe { media_ble_event(output, token, tag, value, data.as_ptr(), data.len()) }
}
#[test]
fn only_the_approved_authenticated_input_can_deliver_a_copied_map() {
    use crate::device::bluetooth::pairing::Event;
    let id = Identity {
        kind: 0,
        address: [3; 6],
    };
    radio::issue(Request::Connect(4, id));
    inject(
        false,
        1,
        MEDIA_BLE_EVENT_MAP,
        0,
        hid_input::sample::KEYBOARD,
    );
    inject(false, 1, MEDIA_BLE_EVENT_AUTH, 0, &[]);
    assert!(radio::next().unwrap().is_none());
    let Some((4, Event::Prompt { token, .. })) = radio::next().unwrap() else {
        panic!()
    };
    assert!(radio::peer().is_none());
    radio::issue(Request::Approve(4, id, token));
    let Some((4, Event::Secured { descriptor, .. })) = radio::next().unwrap() else {
        panic!()
    };
    assert_eq!(descriptor, hid_input::sample::KEYBOARD);
    inject(false, 1, MEDIA_BLE_EVENT_REPORT, 1, &[0; 17]);
    assert!(radio::peer().is_none());
    radio::issue(Request::Stop);
    radio::restore(id);
    inject(false, 1, MEDIA_BLE_EVENT_LOST, 0, &[]);
    inject(false, 2, MEDIA_BLE_EVENT_AUTH, 0, &[]);
    inject(
        false,
        2,
        MEDIA_BLE_EVENT_MAP,
        0,
        hid_input::sample::KEYBOARD,
    );
    for _ in 0..3 {
        radio::next().unwrap();
    }
    assert_eq!(radio::peer().unwrap().token.get(), 2);
    assert!(!radio::remove(id));
    radio::issue(Request::Stop);
    radio::restore(id);
    assert!(INPUT.current(LinkId::new(3).unwrap()));
    radio::issue(Request::Stop);
    inject(false, 3, MEDIA_BLE_EVENT_AUTH, 0, &[]);
    assert!(!INPUT.current(LinkId::new(3).unwrap()));
    assert!(radio::next().unwrap().is_none());
}

#[test]
fn subscription_before_save_and_recycled_player_handle() {
    use crate::device::bluetooth::{
        player::{Page, Player, Radio},
        tests::Memory,
    };
    use puck_profiles::devices::Devices;
    let store = Memory::default();
    let mut devices = Devices::open(&store).unwrap();
    let mut p = Player::load(&devices, &store, player::MEDIA, player::NAV).unwrap();
    let mut r = player::Adapter::default();
    p.open(1);
    p.tap(1, &mut devices, &store, &mut r, 2);
    inject(true, 1, MEDIA_BLE_EVENT_CONNECTED, 7 << 8, &[4; 6]);
    inject(true, 1, MEDIA_BLE_EVENT_AUTH, 0, &[]);
    inject(true, 1, MEDIA_BLE_EVENT_WRITE, 22, &[1, 0]);
    for n in 3..6 {
        r.poll(&mut p, n);
    }
    assert!(matches!(p.page(), Page::Challenge(..)));
    p.tap(1, &mut devices, &store, &mut r, 6);
    r.poll(&mut p, 7);
    assert!(matches!(p.page(), Page::Review(..)));
    assert!(SENT.lock().unwrap().is_empty());
    assert!(p.tap(1, &mut devices, &store, &mut r, 8));
    r.poll(&mut p, 9);
    assert_eq!(*SENT.lock().unwrap(), [(1, 7, 21, 0)]);
    inject(true, 1, MEDIA_BLE_EVENT_LOST, 0, &[]);
    assert!(r.current().is_none());
    r.poll(&mut p, 10);
    r.restore(p.identity().unwrap());
    inject(true, 2, MEDIA_BLE_EVENT_CONNECTED, 7 << 8, &[4; 6]);
    inject(true, 2, MEDIA_BLE_EVENT_AUTH, 0, &[]);
    inject(true, 1, MEDIA_BLE_EVENT_WRITE, 22, &[1, 0]);
    for n in 11..15 {
        r.poll(&mut p, n);
    }
    assert!(p.channels().unwrap().media.is_none());
    inject(true, 2, MEDIA_BLE_EVENT_WRITE, 22, &[1, 0]);
    r.poll(&mut p, 15);
    r.poll(&mut p, 16);
    assert_eq!(*SENT.lock().unwrap(), [(1, 7, 21, 0), (2, 7, 21, 0)]);
    // The final pending advertisement is cancelled at retry exhaustion.
    p.suspend(&mut r);
    r.restore(p.identity().unwrap());
    assert!(OUTPUT.current(LinkId::new(3).unwrap()));
    p.suspend(&mut r);
    inject(true, 3, MEDIA_BLE_EVENT_CONNECTED, 7 << 8, &[4; 6]);
    r.poll(&mut p, 32_000);
    assert!(!OUTPUT.current(LinkId::new(3).unwrap()));
    assert!(r.current().is_none() && !p.connected());
}

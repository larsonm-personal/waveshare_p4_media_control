use super::*;

const APP: &[u8] = b"{\"revision\":7,\"is_on\":true,\"app_id\":\"video\"}\n";

fn linked() -> (ShieldRemote, Poll) {
    let mut remote = ShieldRemote::new(false, "MPLAY");
    let mut poll = Poll::default();
    remote.feed(APP, 1);
    simulated_poll(&mut poll, 10, false, false);
    assert_eq!(remote.update_input(&poll, 10), None);
    remote.presented(&remote.snapshot(10));
    assert_eq!(remote.press(Tap::Key(Key::Play), 20), None);
    assert!(remote.checking());
    (remote, poll)
}

#[test]
fn bad_or_changed_shield_reports_cancel_a_tap_waiting_for_the_receiver() {
    for line in [
        "broken\n",
        "null\n",
        "{}\n",
        "{\"revision\":7,\"is_on\":false}\n",
        "{\"revision\":7,\"is_on\":true,\"app_id\":\"other\"}\n",
        "{\"revision\":7,\"is_on\":true,\"app_id\":null}\n",
        "{\"revision\":8,\"is_on\":true,\"app_id\":\"video\"}\n",
    ] {
        let (mut remote, mut avr) = linked();
        remote.feed(line.as_bytes(), 21);
        simulated_poll(&mut avr, 30, false, false);
        assert_eq!(remote.update_input(&avr, 30), None, "{line:?}");
        assert!(!remote.checking());
        remote.feed(APP, 31);
        assert_eq!(remote.update_input(&avr, 32), None);
        assert_eq!(remote.press(Tap::Key(Key::Play), 32), None);
        assert!(!remote.checking(), "require a newly presented screen");
    }
}

#[test]
fn a_heartbeat_does_not_replace_a_fresh_input_check() {
    let (mut remote, mut avr) = linked();
    remote.feed(APP, 21);
    assert_eq!(remote.update_input(&avr, 22), None);
    assert!(remote.checking());
    simulated_poll(&mut avr, 23, false, false);
    assert_eq!(remote.update_input(&avr, 23).as_deref(), Some("7 toggle\n"));
    assert_eq!(remote.update_input(&avr, 24), None);
}

#[test]
fn closed_or_slow_feed_cannot_authorize_a_tap() {
    let (mut remote, mut avr) = linked();
    remote.finish();
    simulated_poll(&mut avr, 30, false, false);
    assert_eq!(remote.update_input(&avr, 31), None);

    let mut remote = ShieldRemote::new(false, "");
    remote.feed(&APP[..2], 1);
    remote.feed(&APP[2..], 3001);
    let frame = remote.snapshot(3001);
    assert_eq!(frame.status, "Feed expired");
    assert!(!frame.face.controls.navigation);
}

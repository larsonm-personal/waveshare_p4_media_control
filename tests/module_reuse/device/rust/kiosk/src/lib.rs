//! Check the kiosk's inactive controls before enrollment. No network is started.
use player_clients::{Delivery, Fault, Peer, android, cast, heos, webos};
use std::hint::black_box;

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    inactive_controls();
    println!("Kiosk clients passed");
}

#[cfg_attr(test, test)]
fn inactive_controls() {
    let mut screen = webos::Client::default();
    let peer = Peer::pinned("192.0.2.4", "");
    assert_eq!(
        screen.connect(peer, "", "Museum kiosk", || false),
        Err(Fault::Rejected)
    );
    assert_eq!(screen.press("up", || false), Delivery::Unavailable);

    let mut pairing = android::Pairing::default();
    assert_eq!(
        pairing.start("192.0.2.7", "Museum kiosk", || true),
        Err(Fault::Cancelled)
    );
    let mut remote = android::Remote::default();
    remote.close();
    assert!(!remote.connected());
    assert!(matches!(remote.poll(), android::Poll::Offline));
    // Neither the default revision nor one retained by a former
    // window permits a key or an edit on a disconnected remote.
    for revision in [0, 1] {
        assert_eq!(
            remote.press("up", revision, || false),
            Delivery::Unavailable
        );
        assert_eq!(
            remote.insert("test", revision, || false),
            Delivery::Unavailable
        );
    }

    assert!(matches!(
        heos::Observer::open("192.0.2.6", &|| true),
        Err(Fault::Cancelled)
    ));
    let _stream = cast::Monitor::new("192.0.2.5");
    // Keep the real Cast reader linked without contacting an endpoint.
    black_box(cast::Monitor::read as fn(&mut cast::Monitor) -> _);
}

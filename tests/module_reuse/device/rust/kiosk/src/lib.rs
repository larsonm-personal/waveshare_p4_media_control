//! Check the kiosk's inactive controls before enrollment. No network is started.
use media_clients::lan::{Delivery, Fault, Peer, android, cast, heos, webos};
use std::hint::black_box;
use std::mem::size_of_val;

#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    let mut screen = webos::Client::default();
    let peer = Peer::pinned("192.0.2.4", "");
    assert_eq!(
        screen.connect(peer, "", "Museum kiosk", || false),
        Err(Fault::Rejected)
    );
    assert_eq!(screen.press("up"), Delivery::Unavailable);

    let mut pairing = android::Pairing::default();
    assert_eq!(
        pairing.start("192.0.2.7", "Museum kiosk", || true),
        Err(Fault::Cancelled)
    );
    let mut remote = android::Remote::default();
    remote.close();
    assert!(!remote.connected());
    assert!(!remote.poll());
    assert_eq!(
        remote.press("up", remote.revision, || false),
        Delivery::Unavailable
    );

    let mut audio = heos::Observer::default();
    assert!(audio.poll().is_err());
    let stream = cast::Monitor::new("192.0.2.5");
    // Keep the real Cast reader linked without contacting an endpoint.
    black_box(cast::Monitor::read as fn(&mut cast::Monitor) -> _);
    println!(
        "client bytes LG={} Android={} HEOS={} Cast={} pairing={}",
        size_of_val(&screen),
        size_of_val(&remote),
        size_of_val(&audio),
        size_of_val(&stream),
        size_of_val(&pairing)
    );
    println!("Kiosk clients passed");
}

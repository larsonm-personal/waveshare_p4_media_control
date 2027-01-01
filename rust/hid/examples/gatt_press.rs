//! One selected clicker and a synthetic output. An application reads
//! Peer from its stack on every notification and gets the destination
//! token from the subscribed player.
use hid_input::{
    Identity, MEDIA_ID, REPORT_MAP,
    host::{Event, Host, Mode, Peer},
    media_keys::{LinkId, PLAY_PAUSE, Router, UP},
};

fn main() {
    let selected = Identity {
        kind: 1,
        address: [1; 6],
    };
    let peer = Peer {
        token: LinkId::new(1).unwrap(),
        identity: selected,
        central: true,
        encrypted: true,
        bonded: true,
    };
    let mode = Mode::Clicker {
        button: PLAY_PAUSE,
        action: PLAY_PAUSE,
    };
    let mut input = Host::open(selected, mode, peer, 0, REPORT_MAP).unwrap();
    let mut router = Router::default();
    let destination = LinkId::new(7).unwrap();
    router.route(Some(destination));
    let mut sent = Vec::new();
    // The report reference is separate. Wait for neutral and ignore repeats.
    for bits in [0, 1, 1, 0] {
        let usage = match input.input(peer, 0, MEDIA_ID.into(), &[bits]) {
            Some(Event::Media(usage)) => usage,
            Some(Event::Release) => UP,
            _ => continue,
        };
        if let Some(report) = router.keypad(usage) {
            assert_eq!(report.link, destination);
            sent.push(report.usage);
        }
    }
    assert_eq!(sent, [PLAY_PAUSE, UP]);
    assert_eq!(input.close(peer.token), None);
    println!("One press and one release, even with a repeated notification.");
}

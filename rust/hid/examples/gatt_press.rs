//! Feed one descriptor and three notifications into an offline remote.
//! In an application, the connected player supplies its ready link ID.
use hid_input::{
    Clicker, MEDIA_ID, REPORT_MAP,
    media_keys::{LinkId, PLAY_PAUSE, Router, UP},
};

fn main() {
    let mut button = Clicker::default();
    assert!(button.open(REPORT_MAP));

    let mut router = Router::default();
    let destination = LinkId::new(7).unwrap();
    router.route(Some(destination));

    // A GATT report reference provides the ID separately from the payload.
    let mut sent = Vec::new();
    for bits in [1, 1, 0] {
        if let Some(usage) = button.input(MEDIA_ID, &[bits])
            && let Some(report) = router.keypad(usage)
        {
            assert_eq!(report.link, destination);
            sent.push(report.usage);
        }
    }
    assert_eq!(sent, [PLAY_PAUSE, UP]);
    button.close();
    assert_eq!(button.input(MEDIA_ID, &[1]), None);
    println!("One press and one release, even with a repeated notification.");
}

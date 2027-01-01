#![cfg(feature = "hid")]
use puck_dial::model::Key;
use puck_panel::PageProbe;
use puck_sim::hid::Panel;
fn tap(panel: &mut Panel, y: i32, now: u64) {
    let key = PageProbe::new(&panel.face).unwrap().at(233, y);
    assert_ne!(key, Key::None, "missing control at {y}");
    panel.press(key, now);
}
#[test]
fn pairing_expires_on_a_static_prompt() {
    let mut p = Panel::new(0);
    tap(&mut p, 143, 1);
    assert!(p.state.requesting);
    assert!(!p.tick(126));
    assert!(p.tick(1001));
    assert_eq!(p.face.menu.rows[3].note, "59 s left");
    assert!(p.tick(60001));
    assert_eq!(p.labels.status, "Pairing timed out");
    p.event("match", 60002);
    assert!(p.labels.comparison.is_empty());
    assert!(!p.state.player_saved);
    tap(&mut p, 143, 60003);
    p.event("match", 60004);
    tap(&mut p, 263, 60005);
    p.event("lan", 60006);
    tap(&mut p, 323, 60007);
    tap(&mut p, 233, 60008);
    tap(&mut p, 233, 60009);
    assert!(!p.face.notice.is_empty());
    assert!(!p.tick(60134));
    assert!(p.tick(61409));
    assert!(p.face.notice.is_empty());
}

#[test]
fn a_denon_only_outage_requires_a_fresh_choice_and_one_release() {
    let mut p = Panel::new(0);
    tap(&mut p, 143, 1);
    p.event("match", 2);
    tap(&mut p, 263, 3);
    tap(&mut p, 263, 4);
    tap(&mut p, 203, 5);
    p.event("prev", 6);
    tap(&mut p, 323, 7);
    assert!(p.state.player_on && p.state.clicker_on);
    p.event("receiver", 10);
    p.tick(6010);
    assert_eq!(p.labels.status, "Routing paused");
    p.event("tap", 6011);
    assert!(!p.turn(1, 6012));
    tap(&mut p, 233, 6013);
    assert_eq!(p.labels.status, "Phone remote");
    assert_eq!(p.face.detail, "Playback unknown");
    let counts = |p: &Panel| {
        p.labels
            .note
            .split_whitespace()
            .filter_map(|part| part.parse::<u32>().ok())
            .collect::<Vec<_>>()
    };
    assert_eq!(counts(&p), [0, 0]);
    p.event("hold", 6014);
    assert_eq!(counts(&p), [1, 0]);
    p.event("receiver", 6015);
    p.tick(7000);
    assert_eq!(counts(&p), [1, 1]);
    assert!(p.state.held);
    p.event("hold", 7001);
    assert_eq!(counts(&p), [1, 1]);
    p.event("tap", 7002);
    assert_eq!(counts(&p), [2, 2]);
    p.event("receiver", 7010);
    p.tick(13010);
    assert_eq!(p.labels.status, "Routing paused");
    p.event("tap", 13011);
    assert_eq!(counts(&p), [2, 2]);
}

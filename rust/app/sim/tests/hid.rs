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

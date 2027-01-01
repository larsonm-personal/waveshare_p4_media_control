use puck_config::files::factory;
use puck_dial::model::{Key, View};
use puck_panel::{Edge, Point, TouchSurface};
use puck_sim::Dial;

#[test]
fn settings_from_demo_scenes() {
    let mut dial = Dial::new(factory().model.clone(), 0);
    let mut panel = TouchSurface::default();
    let mut now = 0;
    let mut tap = |dial: &mut Dial, y, key| {
        panel.controls(&dial.face).unwrap();
        let point = Point { x: 233, y };
        panel.pointer(Edge::Down, point);
        let release = panel.pointer(Edge::Up, point);
        assert_eq!(release.key, key);
        now += 100;
        dial.press(release.key, now);
    };

    assert_eq!(dial.face.view, View::Home);
    tap(&mut dial, 411, Key::Scenes);
    assert_eq!(dial.face.view, View::Scenes);
    // The demo has no Preview button. The entire footer opens Settings.
    tap(&mut dial, 411, Key::Settings);
    assert_eq!(dial.face.view, View::Settings);
    let original = dial.face.settings;
    tap(&mut dial, 143, Key::ScreenTimeout);
    let screen = dial.face.settings.dark_after;
    assert_ne!(screen, original.dark_after);
    assert_eq!(dial.face.settings.sleep_after, original.sleep_after);
    tap(&mut dial, 203, Key::SleepTimeout);
    assert_ne!(dial.face.settings.sleep_after, original.sleep_after);
    assert_eq!(dial.face.settings.dark_after, screen);
    tap(&mut dial, 411, Key::PageBack);
    assert_eq!(dial.face.view, View::Scenes);
    tap(&mut dial, 55, Key::Home);
    assert_eq!(dial.face.view, View::Home);
}

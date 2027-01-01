use puck_controller::live::{Dial, Facts};
use puck_dial::model::{Key, View};
use puck_panel::Edge;

fn render(dial: &mut Dial) {
    let (_, effects) = dial.update(&Facts::default(), false, None, None).unwrap();
    assert!(effects.scene_action.is_none());
    assert!(!dial.scene.pending());
}

fn tap(dial: &mut Dial, x: i32, y: i32) {
    dial.contact(Edge::Down, x, y);
    dial.contact(Edge::Up, x, y);
    render(dial);
}

#[test]
fn settings_from_live_scenes() {
    let mut d = Dial::new(None, None);
    render(&mut d);
    assert_eq!(d.face.view, View::Home);
    assert_eq!(d.surface.at(233, 411), Key::Scenes);
    tap(&mut d, 233, 411);
    assert_eq!(d.face.view, View::Scenes);

    // Fixed panel coordinates independent of the layout calculation.
    assert_eq!(d.surface.at(233, 411), Key::PreviewScenes);
    assert_eq!(d.surface.at(272, 411), Key::PreviewScenes);
    assert_eq!(d.surface.at(273, 411), Key::Settings);
    assert_eq!(d.surface.at(299, 411), Key::Settings);
    tap(&mut d, 233, 411);
    assert_eq!(d.face.view, View::ScenePreview);
    tap(&mut d, 233, 411);
    assert_eq!(d.face.view, View::Scenes);

    d.contact(Edge::Down, 299, 411);
    d.contact(Edge::Lost, 299, 411);
    render(&mut d);
    assert_eq!(d.face.view, View::Scenes);
    tap(&mut d, 299, 411);
    assert_eq!(d.face.view, View::Settings);

    let original = d.face.settings;
    assert_eq!(d.surface.at(233, 143), Key::ScreenTimeout);
    tap(&mut d, 233, 143);
    let screen = d.face.settings.dark_after;
    assert_ne!(screen, original.dark_after);
    assert_eq!(d.face.settings.sleep_after, original.sleep_after);
    assert_eq!(d.surface.at(233, 203), Key::SleepTimeout);
    tap(&mut d, 233, 203);
    assert_ne!(d.face.settings.sleep_after, original.sleep_after);
    assert_eq!(d.face.settings.dark_after, screen);

    tap(&mut d, 233, 411);
    assert_eq!(d.face.view, View::Scenes);
    tap(&mut d, 233, 55);
    assert_eq!(d.face.view, View::Home);
}

#[test]
fn local_preview_preserves_the_picker_and_settings_scroll_windows() {
    let mut d = Dial::new(None, None);
    d.press(Key::Settings);
    render(&mut d);
    d.turn(-6);
    render(&mut d);
    let settings = d.face.list;
    assert_ne!(settings.position(), 0);
    d.press(Key::Scenes);
    render(&mut d);
    tap(&mut d, 204, 411);
    assert_eq!(d.face.view, View::ScenePreview);
    d.turn(-4);
    render(&mut d);
    let picker = d.face.list;
    assert_eq!(picker.first, 1);
    tap(&mut d, 233, 143);
    assert_eq!(d.face.choices.title, "Blu-ray");
    tap(&mut d, 233, 411);
    assert_eq!(d.face.list, picker);
    tap(&mut d, 233, 411);
    assert_eq!(d.face.view, View::Scenes);
    tap(&mut d, 299, 411);
    assert_eq!(d.face.view, View::Settings);
    assert_eq!(d.face.list, settings);
    d.turn(6);
    render(&mut d);
    assert_eq!(d.face.list.position(), 0);
}

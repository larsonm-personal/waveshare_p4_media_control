//! A minimal offscreen dial. A physical device supplies its own LVGL
//! display and pointer driver instead of Screen.
use puck_panel::{
    Area, PageProbe, Point,
    lvgl::{Display, Runtime, Screen},
};
use puck_policy::model::*;

fn pointer(display: &mut Display, screen: &Screen<'_>, offset: i32, down: bool) -> Vec<Key> {
    screen.send(233, 233 + offset, down);
    let mut keys = Vec::new();
    while let Some((edge, point)) = display.widget.take() {
        let event = display.surface.pointer(edge, point);
        let key = event.key;
        if key != Key::None {
            keys.push(key);
        }
    }
    keys
}
fn browser(display: &mut Display, y: i32) -> Key {
    let point = Point { x: 233, y };
    display.surface.browser(point, point).key
}
fn main() {
    let runtime = Runtime::init();
    let screen = Screen::new(&runtime, 466, 466, 32, 466);
    // SAFETY: the screen and its session outlive the display.
    let mut dial = unsafe { Display::new(Area::FULL, None) };
    let mut face = Face {
        source: "Example".into(),
        ..Default::default()
    };
    face.controls.volume = true;
    face.controls.playback = true;
    face.show_db(-40.);
    dial.show(&face);
    screen.refresh();
    let press = |dial: &mut Display, y| assert!(pointer(dial, &screen, y, true).is_empty());
    let release = |dial: &mut Display, face: &Face| {
        dial.show(face);
        pointer(dial, &screen, 0, false)
    };
    // A swipe back to its start is still a swipe.
    press(&mut dial, 0);
    press(&mut dial, 40);
    press(&mut dial, 0);
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    assert_eq!(release(&mut dial, &face), [Key::Play]);

    // A held finger cannot acquire a new action when the page changes.
    press(&mut dial, 0);
    face.view = View::Scenes;
    face.can_turn_off = true;
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    assert_eq!(release(&mut dial, &face), [Key::Off]);

    face.view = View::Pairing;
    face.list = ListWindow::new(5);
    for id in ["a", "b", "c", "d", "e"] {
        face.choices.rows.push(Row {
            id: id.into(),
            ..Row::new("Same model", "", true)
        });
    }
    dial.show(&face);
    press(&mut dial, 0);
    dial.widget.cancel();
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    face.choices.rows.swap(0, 2);
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    face.list_revision += 1;
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    assert_eq!(release(&mut dial, &face), [Key::Row3]);
    face.list.pixels(30);
    dial.show(&face);
    assert_eq!(browser(&mut dial, 340), Key::Row5);
    assert_eq!(face.selected_row(Key::Row5), Some(4));

    let menu = &mut face.pages_mut().menus[MenuSource::Pairing as usize];
    menu.select = false;
    menu.back = Key::CloseMenu;
    face.choices.cursor = 4;
    dial.show(&face);
    assert_eq!(browser(&mut dial, 340), Key::None);
    assert_eq!(face.keyboard(0x28), Key::None);
    face.choices.rows.clear();
    face.list = ListWindow::default();
    dial.show(&face);
    assert_eq!(browser(&mut dial, 411), Key::CloseMenu);
    assert_eq!(face.keyboard(0x29), Key::CloseMenu);

    // The same key can point to a different device after a layout change.
    face.view = View::Home;
    face.home_scene = Some("shield".into());
    dial.show(&face);
    press(&mut dial, 0);
    face.home_scene = Some("roku".into());
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    face.home_scene = Some(String::new());
    dial.show(&face);
    face.home_scene = Some("roku".into());
    assert!(release(&mut dial, &face).is_empty());
    press(&mut dial, 0);
    dial.show(&face);
    assert_eq!(release(&mut dial, &face), [Key::Play]);
    face.home_scene = None;

    face.view = View::Settings;
    face.restore = Restore::Ready;
    face.display_save = DisplaySave::Ready;
    face.has_pairing = true;
    face.has_shortcuts = true;
    let sections = &mut face.pages_mut().settings.sections;
    sections.fill(Key::None);
    sections[..5].copy_from_slice(&[
        Key::SaveDisplay,
        Key::PairEquipment,
        Key::Shortcuts,
        Key::RestoreDefaults,
        Key::DisplayRows,
    ]);
    face.sync_settings();
    face.list.pixels(20);
    dial.show(&face);
    assert_eq!(browser(&mut dial, 123), Key::None);
    assert_eq!(browser(&mut dial, 303), Key::RestoreDefaults);
    face.restore = Restore::Confirm;
    dial.show(&face);
    let confirm = PageProbe::new(&face).unwrap();
    assert_eq!(confirm.at(233, 303), Key::None);
    assert_eq!(confirm.at(233, 143), Key::ConfirmDefaults);
    assert_eq!(browser(&mut dial, 143), Key::None);
    println!("Dial press and release checks passed");
}
#[test]
fn check_contacts() {
    main();
}

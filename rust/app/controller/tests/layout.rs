//! A saved page must install matching controls and drawing geometry.
//! File round trips and invalid documents are checked by puck-config.
use puck_config::files::factory;
use puck_dial::model::{Face, Key, ListWindow, MenuSource, Row, View};
use puck_panel::PageProbe;
use serde_json::json;

#[test]
fn hidden_slots_do_not_intercept_visible_controls() {
    let mut pages = factory().wheel["pages"].clone();
    pages["scenes"]["top_left"] = json!("none");
    pages["scenes"]["bottom_right"] = json!("none");
    pages["scenes"]["regions"]["bottom_left"]["angle"] = json!([180, 0]);
    pages["scenes"]["regions"]["top_right"]["angle"] = json!([0, 180]);
    pages["home"]["top"] = json!("none");
    pages["home"]["regions"]["right"]["angle"] = json!([315, 135]);
    pages["keypad"]["top_left"] = json!("none");
    pages["keypad"]["regions"]["up"]["center"] = json!([-112, -94]);
    let saved = factory()
        .with_section("pages", &pages.to_string(), 1, 1)
        .unwrap();
    let mut face = Face::default();
    saved.model.pages.install(&mut face, "");
    face.view = View::Scenes;
    for (tile, target) in face.scene_tiles.iter_mut().zip(&saved.model.targets[1..]) {
        tile.label = target.label.clone();
    }
    face.can_turn_off = true;
    let taps = PageProbe::new(&face).unwrap();
    for (x, y, key) in [
        (130, 130, Key::Scene3),
        (130, 336, Key::Scene3),
        (336, 130, Key::Scene2),
        (336, 336, Key::Scene2),
        (233, 55, Key::Home),
        (233, 411, Key::Settings),
        (233, 233, Key::Off),
    ] {
        assert_eq!(taps.at(x, y), key, "({x},{y})");
    }
    face.view = View::Home;
    face.controls.playback = true;
    assert_eq!(PageProbe::new(&face).unwrap().at(233, 55), Key::Next);
    face.view = View::Keypad;
    face.controls.navigation = false;
    assert_eq!(PageProbe::new(&face).unwrap().at(121, 139), Key::None);
    face.controls.navigation = true;
    let pad = PageProbe::new(&face).unwrap();
    assert_eq!(pad.at(121, 139), Key::NavUp);
    assert_eq!(pad.at(233, 139), Key::None);
}

#[test]
fn pairing_targets_follow_the_custom_scrolled_list() {
    let mut pages = factory().wheel["pages"].clone();
    pages["menus"][MenuSource::Pairing as usize]["list"] = json!({
        "height": 54, "width": 320, "y": -8,
        "exit": {"center": [-48,148], "size": [144,44]}, "exit_label":"Leave"
    });
    let saved = factory().model.read_pages(&pages).unwrap();
    let mut face = Face::default();
    saved.install(&mut face, "");
    face.view = View::Pairing;
    face.choices.rows = vec![Row::new("Device", "", true); 6];
    face.list = ListWindow {
        first: 0,
        count: 6,
        offset: 30,
    };
    let taps = PageProbe::new(&face).unwrap();
    for (x, y, key) in [
        (233, 411, Key::None),
        (185, 381, Key::Back),
        (233, 116, Key::None),
        (233, 117, Key::Row1),
        (233, 143, Key::Row1),
        (233, 144, Key::Row2),
        (233, 332, Key::Row5),
        (233, 333, Key::None),
        (393, 190, Key::None),
        (392, 190, Key::Row2),
    ] {
        assert_eq!(taps.at(x, y), key, "({x},{y})");
    }
}

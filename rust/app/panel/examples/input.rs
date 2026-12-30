//! Use the dial's input map without a display library or a device driver.
use puck_dial::model::{Face, Key, View};
use puck_panel::{Edge, Point, TouchSurface};

fn main() {
    let mut face = Face::default();
    face.controls.playback = true;
    let center = Point { x: 233, y: 233 };
    let mut screen = TouchSurface::default();
    screen.controls(&face).unwrap();

    // Resolve once on release. The application decides how to handle the key.
    assert_eq!(screen.pointer(Edge::Down, center).key, Key::None);
    assert_eq!(screen.pointer(Edge::Up, center).key, Key::Play);

    // A new playback destination can look identical. Cancel the old press.
    screen.pointer(Edge::Down, center);
    screen.bindings_changed();
    assert_eq!(screen.pointer(Edge::Up, center).key, Key::None);
    assert_eq!(screen.browser(center, center).key, Key::Play);

    // Publishing a new page retires its predecessor's targets.
    screen.pointer(Edge::Down, center);
    face.view = View::Scenes;
    face.can_turn_off = true;
    screen.controls(&face).unwrap();
    assert_eq!(screen.pointer(Edge::Up, center).key, Key::None);
    assert_eq!(screen.at(center.x, center.y), Key::Off);
    println!("The dial accepted a fresh tap and rejected both stale releases.");
}

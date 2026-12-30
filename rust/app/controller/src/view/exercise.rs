//! Probe the positions actually drawn for Webmin, using the same map
//! the LCD accepts. Running this check never dispatches a command.
use super::{PageProbe, PreviewRenderer};
use crate::prelude::*;
use puck_dial::model::*;
use puck_panel::glyphs;
use puck_panel::lvgl::Metrics;
use std::sync::Arc;

fn check(face: &Face, targets: &[(&str, Key)]) -> Result<()> {
    let mut renderer = PreviewRenderer::new(&Metrics);
    let frame = renderer.render(face, || ()).map_err(|_| "Invalid frame")?;
    let page = PageProbe::new(face).map_err(|_| "Invalid page")?;
    for &(label, key) in targets {
        let found = frame
            .labels()
            .find(|(_, text)| text.contains(label))
            .map(|(At(x, y, _), _)| page.at(x, y));
        if found != Some(key) {
            return Err(format!("OTA layout mismatch {label}"));
        }
    }
    Ok(())
}

pub fn layouts(pages: Arc<Bindings>) -> Result<()> {
    use Key::*;
    let mut f = Box::new(Face {
        pages,
        ..Default::default()
    });
    f.controls.volume = true;
    f.controls.navigation = true;
    f.controls.playback = true;
    check(
        &f,
        &[
            (glyphs::VOLUME_MAX, Mute),
            (glyphs::PREV, Previous),
            (glyphs::NEXT, Next),
            ("Scenes", Scenes),
            ("Play", Play),
        ],
    )?;
    f.view = View::Scenes;
    f.can_turn_off = true;
    for (i, tile) in f.scene_tiles.iter_mut().enumerate() {
        tile.label = format!("Tile {}", i + 1);
    }
    check(
        &f,
        &[
            ("Home", Home),
            ("Settings", Settings),
            ("All off", Off),
            ("Tile 1", Scene1),
            ("Tile 2", Scene2),
            ("Tile 3", Scene3),
            ("Tile 4", Scene4),
        ],
    )?;
    f.can_turn_off = false;
    f.can_retry_off = true;
    check(&f, &[("Retry off", RetryOff)])?;
    f.view = View::Keypad;
    check(
        &f,
        &[
            ("Back", NavBack),
            ("Home", NavHome),
            ("OK", Select),
            (glyphs::UP, NavUp),
            (glyphs::DOWN, NavDown),
            (glyphs::LEFT, NavLeft),
            (glyphs::RIGHT, NavRight),
            (glyphs::PREV, Previous),
            (glyphs::NEXT, Next),
            ("Done", Home),
            ("Play / Pause", Play),
        ],
    )?;
    f.view = View::Home;
    f.volume_only = true;
    check(
        &f,
        &[
            (glyphs::VOLUME_MAX, Mute),
            (glyphs::MINUS, Quieter),
            (glyphs::PLUS, Louder),
            ("Screen off", ScreenOff),
        ],
    )?;
    f.volume_only = false;
    remote_controls(&mut f)?;
    observer_controls(&mut f)
}

fn remote_controls(f: &mut Face) -> Result<()> {
    use Key::*;
    f.view = View::Remote;
    f.source = "Phone".into();
    check(
        f,
        &[
            ("Control Shield", ControlShield),
            ("Pair a device", Settings),
            ("Devices", Settings),
        ],
    )?;
    f.remote = RemoteState::Saved;
    check(f, &[("Connect Phone", ConnectRemote)])?;
    f.remote = RemoteState::Ready;
    check(f, &[("Control Phone", UseRemote)])?;
    f.remote = RemoteState::Active;
    f.controls.navigation = false;
    check(
        f,
        &[
            ("Exit remote", Back),
            (glyphs::PREV, Previous),
            (glyphs::NEXT, Next),
            ("Play / Pause", Play),
        ],
    )?;
    Ok(())
}

fn observer_controls(f: &mut Face) -> Result<()> {
    use Key::*;
    f.view = View::Step;
    f.controls.volume = false;
    f.step_action = ArmStep;
    check(f, &[("Arm one step", ArmStep), ("Locked", None)])?;
    f.controls.volume = true;
    f.step_action = CancelStep;
    check(f, &[("Cancel", CancelStep), ("0.5 dB", Quieter)])?;
    f.view = View::Home;
    f.observer = "Observer".into();
    f.observer_settings = true;
    check(f, &[("Settings", Settings), ("Phone", None)])?;
    f.view = View::Playback;
    check(f, &[("Read only", None), ("Phone", None)])
}

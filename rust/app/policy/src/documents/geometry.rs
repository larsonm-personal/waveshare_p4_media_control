//! Cross-page geometry validation. Validate the resolved layout, including
//! defaults, hidden controls and each scene's changes to the Home ring.
mod input;
use super::{ResultDoc, Writer};
use crate::model::{Bindings, Circle, ListGeometry as List, RingRegions};
use crate::{
    gestures::RADIUS,
    model::{At, Key, Rect, Sector},
};
use core::fmt;
pub(super) use input::Layout;

const DIRECTIONS: [&str; 4] = crate::model::HOME_SLOTS;
const TILES: [&str; 4] = crate::model::TILE_SLOTS;
const CIRCLES: [&str; 9] = crate::model::KEYPAD_SLOTS;
#[derive(Clone, Copy)]
struct Ring {
    hub: i32,
    sectors: [Sector; 4],
    keys: [Key; 4],
}
impl Ring {
    fn new(r: RingRegions, keys: [Key; 4]) -> Self {
        Self {
            hub: r.center,
            sectors: r.sectors,
            keys,
        }
    }
    fn shown(&self, i: usize) -> bool {
        self.keys[i] != Key::None
    }
}
fn square(n: i32) -> i32 {
    n * n
}
impl Sector {
    fn covers(self, a: i32) -> bool {
        if self.2 <= self.3 {
            (self.2..self.3).contains(&a)
        } else {
            a >= self.2 || a < self.3
        }
    }
    fn crosses(self, other: Self) -> bool {
        self.0 < other.1 && self.1 > other.0 && (self.covers(other.2) || other.covers(self.2))
    }
}
impl Rect {
    fn overlaps(self, other: Self) -> bool {
        2 * (self.0 - other.0).abs() < self.2 + other.2
            && 2 * (self.1 - other.1).abs() < self.3 + other.3
    }
    fn touches(self, c: &Circle) -> bool {
        let dx = ((self.0 - c.0).abs() - self.2 / 2).max(0);
        let dy = ((self.1 - c.1).abs() - self.3 / 2).max(0);
        square(dx) + square(dy) <= square(c.2)
    }
    fn on_dial(self) -> bool {
        square(self.0.abs() + (self.2 + 1) / 2) + square(self.1.abs() + self.3 / 2)
            <= square(RADIUS)
    }
    fn top(self) -> i32 {
        self.1 - self.3 / 2
    }
    fn bottom(self) -> i32 {
        self.1 + self.3 / 2
    }
}

impl Writer<'_> {
    fn bar(&mut self, b: Rect, width: i32, at: fmt::Arguments<'_>) -> ResultDoc {
        if b.2 < width || b.3 < 44 || b.2 % 2 != 0 || b.3 % 2 != 0 || !b.on_dial() {
            return Err(self.invalid(format_args!(
                "Use even sizes and keep the entire bar on screen at {at}"
            )));
        }
        Ok(())
    }
    fn ring(&mut self, r: &Ring, path: fmt::Arguments<'_>, tiles: bool, step: bool) -> ResultDoc {
        if r.hub > RADIUS || r.hub < (if tiles { 76 } else { 137 }) {
            return Err(self.invalid(format_args!(
                "Center too small for the readout at {path}.regions.center"
            )));
        }
        let slots = if tiles { TILES } else { DIRECTIONS };
        for (i, &name) in slots.iter().enumerate() {
            if step && i % 2 == 1 {
                continue;
            }
            let s = r.sectors[i];
            let sweep = (s.3 - s.2).rem_euclid(360);
            let small = if tiles {
                s.tile_edge() - s.0 < 90 || sweep < 50
            } else {
                s.thickness() < 44 || sweep < 30
            };
            if small
                || s.0 < 0
                || s.1 > RADIUS
                || !(0..360).contains(&s.2)
                || !(0..360).contains(&s.3)
            {
                return Err(self.invalid(format_args!("Sector too small at {path}.regions.{name}")));
            }
            // Only an explicit "none" releases space. A disabled action may return.
            if !r.shown(i) {
                continue;
            }
            if s.0 < r.hub {
                return Err(self.invalid(format_args!(
                    "Sector overlaps the center at {path}.regions.{name}"
                )));
            }
            for (j, prior) in slots.iter().enumerate().take(i) {
                if r.shown(j) && s.crosses(r.sectors[j]) {
                    return Err(self.invalid(format_args!(
                        "Sector overlaps {prior} at {path}.regions.{name}"
                    )));
                }
            }
        }
        Ok(())
    }
    fn home_ring(&mut self, r: &Ring, path: fmt::Arguments<'_>) -> ResultDoc {
        if !r.keys.contains(&Key::Scenes) {
            return Err(self.invalid(format_args!(
                "Keep a scenes button on the Home ring at {path}"
            )));
        }
        self.ring(r, path, false, false)
    }
    fn nav(&mut self, bar: Rect, hub: i32, upper: bool, path: &str) -> ResultDoc {
        self.bar(bar, 144, format_args!("{path}"))?;
        if (bar.1 < 0) != upper || bar.1.abs() - bar.3 / 2 < hub {
            return Err(self.invalid(format_args!(
                "Keep navigation clear of the center at {path}"
            )));
        }
        Ok(())
    }
    fn scene_tiles(&mut self, g: &Bindings) -> ResultDoc {
        let r = Ring::new(g.scenes.regions, g.scenes.tiles);
        self.ring(&r, format_args!("pages.scenes"), true, false)?;
        self.nav(g.scenes.top_bar, r.hub, true, "pages.scenes.regions.top")?;
        self.nav(
            g.scenes.bottom_bar,
            r.hub,
            false,
            "pages.scenes.regions.bottom",
        )?;
        for (i, name) in TILES.iter().enumerate() {
            if !r.shown(i) {
                continue;
            }
            let p = r.sectors[i].tile_label();
            let icon = Circle(p.x, p.y, 32);
            if g.scenes.top_bar.touches(&icon) || g.scenes.bottom_bar.touches(&icon) {
                return Err(self.invalid(format_args!(
                    "Tile under navigation at pages.scenes.regions.{name}"
                )));
            }
        }
        Ok(())
    }
    fn keypad(&mut self, g: &Bindings) -> ResultDoc {
        let path = "pages.keypad.regions";
        let (done, transport) = (g.keypad.regions.done, g.keypad.regions.transport);
        self.bar(done, 144, format_args!("{path}.done"))?;
        self.bar(transport, 144, format_args!("{path}.transport"))?;
        if done.overlaps(transport) {
            return Err(self.invalid(format_args!("Overlapping bars at {path}")));
        }
        let pad = &g.keypad;
        for (i, c) in pad.regions.circles.iter().enumerate() {
            let name = CIRCLES[i];
            if !(30..=RADIUS).contains(&c.2) || square(c.0) + square(c.1) > square(RADIUS - c.2) {
                return Err(
                    self.invalid(format_args!("Circle outside the display at {path}.{name}"))
                );
            }
            if pad.keys[i] == Key::None {
                continue;
            }
            if done.touches(c) || transport.touches(c) {
                return Err(self.invalid(format_args!("Circle overlaps a bar at {path}.{name}")));
            }
            for (j, p) in pad.regions.circles[..i].iter().enumerate() {
                if pad.keys[j] != Key::None
                    && square(c.0 - p.0) + square(c.1 - p.1) <= square(c.2 + p.2)
                {
                    return Err(self.invalid(format_args!(
                        "Circle overlaps {} at {path}.{name}",
                        CIRCLES[j]
                    )));
                }
            }
        }
        Ok(())
    }

    fn viewer(&mut self, g: &Bindings) -> ResultDoc {
        let path = "pages.handset.regions";
        let (l, r, t, f) = (
            g.layout.handset.left,
            g.layout.handset.right,
            g.layout.handset.track,
            g.layout.handset.feedback,
        );
        self.bar(l, 88, format_args!("{path}.left"))?;
        self.bar(r, 88, format_args!("{path}.right"))?;
        self.bar(f, 144, format_args!("{path}.feedback"))?;
        self.bar(t, 4, format_args!("{path}.track"))?;
        let edge = g.layout.handset.header_height - RADIUS;
        if !(44..=RADIUS).contains(&g.layout.handset.header_height)
            || l.bottom() > edge
            || r.bottom() > edge
            || l.overlaps(r)
        {
            return Err(self.invalid(format_args!(
                "Keep both buttons separate and inside the header at {path}"
            )));
        }
        let At(x, y, w) = g.layout.handset.title;
        let title = Rect(x, y, w, 22);
        if w != 0
            && (w < 0
                || !title.on_dial()
                || title.bottom() > edge
                || title.overlaps(l)
                || title.overlaps(r))
        {
            return Err(self.invalid(format_args!(
                "Keep the title clear of buttons in the header at pages.handset.readouts.title"
            )));
        }
        if t.2 > 16 || t.0.abs() - t.2 / 2 - 1 < 150 || t.top() < edge {
            return Err(self.invalid(format_args!(
                "Use a narrow track along either edge below the header at {path}"
            )));
        }
        if f.top() < edge || f.overlaps(t) {
            return Err(self.invalid(format_args!(
                "Keep feedback clear of the header and scroll track at {path}"
            )));
        }
        Ok(())
    }
    fn list_layout(&mut self, l: List, path: fmt::Arguments<'_>) -> ResultDoc {
        self.bar(l.exit, 144, format_args!("{path}.list.exit"))?;
        if !(316..=344).contains(&l.width)
            || !(54..=66).contains(&l.height)
            || l.y.abs() > 16
            || l.width % 2 != 0
            || l.height % 2 != 0
            || l.y - 2 * l.height < -146
            || l.y + 2 * l.height + 6 > l.exit.top()
        {
            return Err(self.invalid(format_args!(
                "Use even sizes and keep the list clear of the title and exit at {path}"
            )));
        }
        Ok(())
    }
    pub(super) fn geometry(&mut self, layout: &Layout, scenes: &[&str]) -> ResultDoc {
        let g = &*layout.bindings;
        self.viewer(g)?;
        self.list_layout(
            g.layout.settings.list.geometry,
            format_args!("pages.settings"),
        )?;
        for (row, &i) in layout.menus.iter().flatten().enumerate() {
            self.list_layout(
                g.layout.menus[i].geometry,
                format_args!("pages.menus[{row}]"),
            )?;
        }
        self.bar(
            g.remote_button,
            88,
            format_args!("pages.home.regions.full_remote"),
        )?;
        self.home_ring(
            &Ring::new(g.home.regions, g.home.ring),
            format_args!("pages.home"),
        )?;
        self.ring(
            &Ring::new(g.favorites.regions, g.favorites.ring),
            format_args!("pages.favorites"),
            false,
            false,
        )?;
        self.scene_tiles(g)?;
        self.ring(
            &Ring::new(g.handsets.regions, g.handsets.tiles),
            format_args!("pages.handsets"),
            true,
            false,
        )?;
        self.keypad(g)?;
        self.ring(
            &Ring::new(g.receiver.regions, g.receiver.ring),
            format_args!("pages.receiver"),
            false,
            false,
        )?;
        self.ring(
            &Ring::new(
                g.remote.regions,
                [
                    Key::ControlShield,
                    g.remote.right,
                    g.remote.bottom,
                    g.remote.left,
                ],
            ),
            format_args!("pages.remote"),
            false,
            false,
        )?;
        self.ring(
            &Ring::new(
                g.step.regions,
                [g.step.cancel, Key::None, g.step.bottom, Key::None],
            ),
            format_args!("pages.step"),
            false,
            true,
        )?;
        self.bar(
            g.network.bar,
            88,
            format_args!("pages.network.regions.back"),
        )?;
        self.nav(g.observer.bar, 137, false, "pages.observer.regions.bottom")?;
        for edits in &layout.actions.by_scene {
            if edits.ring.iter().all(Option::is_none) {
                continue;
            }
            let id = scenes[edits.scene];
            let mut home = Ring::new(g.home.regions, g.home.ring);
            for (i, change) in edits.ring.iter().enumerate() {
                if let Some(binding) = change {
                    home.keys[i] = binding.key(i);
                }
            }
            self.home_ring(&home, format_args!("pages.home.by_scene.{id}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjacent_edges_and_wrap() {
        let top = Sector(137, 233, 315, 45);
        assert!(!top.crosses(Sector(137, 233, 45, 135)));
        assert!(!top.crosses(Sector(137, 233, 225, 315)));
        assert!(top.crosses(Sector(137, 233, 44, 135)));
        assert!(top.crosses(Sector(137, 233, 225, 316)));
        assert!(!top.crosses(Sector(0, 137, 5, 35)));
        assert!(top.crosses(Sector(0, 138, 5, 35)));
        let center = Rect(0, 0, 50, 50);
        assert!(!center.overlaps(Rect(0, 50, 50, 50)));
        assert!(center.touches(&Circle(0, 55, 30)));
        assert!(!center.touches(&Circle(0, 56, 30)));
    }
    #[test]
    fn hidden_slots_release_space_until_a_scene_needs_them() {
        let mut bytes = [0u8; 128];
        let mut w = Writer::new(&mut bytes);
        let mut ring = Ring {
            hub: 137,
            sectors: [
                Sector(137, 233, 315, 45),
                Sector(137, 233, 315, 135),
                Sector(137, 233, 135, 225),
                Sector(137, 233, 225, 315),
            ],
            keys: [Key::None, Key::Scenes, Key::Previous, Key::Next],
        };
        assert!(w.home_ring(&ring, format_args!("pages.home")).is_ok());
        ring.keys[0] = Key::Settings;
        assert!(
            w.home_ring(&ring, format_args!("pages.home.by_scene.tv"))
                .is_err()
        );
        assert_eq!(
            w.written(),
            b"Sector overlaps top at pages.home.by_scene.tv.regions.right"
        );
        ring.keys[1] = Key::None;
        assert!(
            w.home_ring(&ring, format_args!("pages.home.by_scene.tv"))
                .is_err()
        );
        assert_eq!(
            w.written(),
            b"Keep a scenes button on the Home ring at pages.home.by_scene.tv"
        );
    }
}

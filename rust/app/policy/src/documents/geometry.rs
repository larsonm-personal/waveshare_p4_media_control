//! Cross-page geometry validation. Validate the resolved layout, including
//! defaults, hidden controls and each scene's changes to the Home ring.
use super::{Kind, MENUS, ResultDoc, Value, Writer, controls::key};
use crate::{
    gestures::RADIUS,
    pages::{At, Key, Rect, Sector},
};
use core::{array, fmt};

struct Geometry<'a>(&'a [i32; GEOMETRY_WORDS]);
include!(concat!(env!("OUT_DIR"), "/geometry.rs"));

#[derive(Clone, Copy)]
struct Ring {
    hub: i32,
    sectors: [Sector; 4],
    keys: [i32; 4],
}
struct Pad {
    circles: [Circle; 9],
    keys: [i32; 9],
}
struct Circle(i32, i32, i32);
struct List {
    y: i32,
    width: i32,
    height: i32,
    exit: Rect,
}

fn square(n: i32) -> i32 {
    n * n
}
fn valid_key(k: i32) -> bool {
    Key::read(k) as i32 == k
}

impl Ring {
    fn read(v: &[i32]) -> Self {
        Self {
            hub: v[0],
            sectors: array::from_fn(|i| {
                let s = &v[1 + 4 * i..];
                Sector(s[0], s[1], s[2], s[3])
            }),
            keys: array::from_fn(|i| v[17 + i]),
        }
    }
    fn shown(&self, i: usize) -> bool {
        self.keys[i] != Key::None as i32
    }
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
impl Pad {
    fn read(v: &[i32]) -> Self {
        Self {
            circles: array::from_fn(|i| Circle(v[3 * i], v[3 * i + 1], v[3 * i + 2])),
            keys: array::from_fn(|i| v[27 + i]),
        }
    }
}
impl At {
    fn read(v: &[i32]) -> Self {
        Self(v[0], v[1], v[2])
    }
}
impl List {
    fn read(v: &[i32]) -> Self {
        Self {
            y: v[0],
            width: v[1],
            height: v[2],
            exit: Rect::read(&v[3..]),
        }
    }
}
impl Rect {
    fn read(v: &[i32]) -> Self {
        Self(v[0], v[1], v[2], v[3])
    }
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
                || !valid_key(r.keys[i])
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
        if !r.keys.contains(&(Key::Scenes as i32)) {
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
    fn scene_tiles(&mut self, g: &Geometry<'_>) -> ResultDoc {
        let r = g.scenes();
        self.ring(&r, format_args!("pages.scenes"), true, false)?;
        self.nav(g.top(), r.hub, true, "pages.scenes.regions.top")?;
        self.nav(g.bottom(), r.hub, false, "pages.scenes.regions.bottom")?;
        for (i, name) in TILES.iter().enumerate() {
            if !r.shown(i) {
                continue;
            }
            let p = r.sectors[i].tile_label();
            let icon = Circle(p.x, p.y, 32);
            if g.top().touches(&icon) || g.bottom().touches(&icon) {
                return Err(self.invalid(format_args!(
                    "Tile under navigation at pages.scenes.regions.{name}"
                )));
            }
        }
        Ok(())
    }
    fn keypad(&mut self, g: &Geometry<'_>) -> ResultDoc {
        let path = "pages.keypad.regions";
        let (done, transport) = (g.done(), g.transport());
        self.bar(done, 144, format_args!("{path}.done"))?;
        self.bar(transport, 144, format_args!("{path}.transport"))?;
        if done.overlaps(transport) {
            return Err(self.invalid(format_args!("Overlapping bars at {path}")));
        }
        let pad = g.pad();
        for (i, c) in pad.circles.iter().enumerate() {
            let name = CIRCLES[i];
            if !(30..=RADIUS).contains(&c.2)
                || square(c.0) + square(c.1) > square(RADIUS - c.2)
                || !valid_key(pad.keys[i])
            {
                return Err(
                    self.invalid(format_args!("Circle outside the display at {path}.{name}"))
                );
            }
            if pad.keys[i] == Key::None as i32 {
                continue;
            }
            if done.touches(c) || transport.touches(c) {
                return Err(self.invalid(format_args!("Circle overlaps a bar at {path}.{name}")));
            }
            for (j, p) in pad.circles[..i].iter().enumerate() {
                if pad.keys[j] != Key::None as i32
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

    fn viewer(&mut self, g: &Geometry<'_>) -> ResultDoc {
        let path = "pages.handset.regions";
        let (l, r, t, f) = (g.left(), g.right(), g.track(), g.feedback());
        self.bar(l, 88, format_args!("{path}.left"))?;
        self.bar(r, 88, format_args!("{path}.right"))?;
        self.bar(f, 144, format_args!("{path}.feedback"))?;
        self.bar(t, 4, format_args!("{path}.track"))?;
        let edge = g.header() - RADIUS;
        if !(44..=RADIUS).contains(&g.header())
            || l.bottom() > edge
            || r.bottom() > edge
            || l.overlaps(r)
        {
            return Err(self.invalid(format_args!(
                "Keep both buttons separate and inside the header at {path}"
            )));
        }
        let At(x, y, w) = g.title();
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
    pub fn geometry(&mut self, doc: Value<'_>, words: &[i32; GEOMETRY_WORDS]) -> ResultDoc {
        self.used = 0;
        // Bound arithmetic even for corrupt, non-product callers.
        if words
            .iter()
            .any(|n| !(-2 * RADIUS..=2 * RADIUS).contains(n))
            || doc.kind() != Kind::Object
        {
            return Err(self.invalid(format_args!("Invalid layout data")));
        }
        let g = Geometry(words);
        self.viewer(&g)?;
        self.list_layout(g.settings(), format_args!("pages.settings"))?;
        let Some(menus) = doc
            .get("menus")
            .filter(|v| v.kind() == Kind::Array && v.count() <= MENUS.len())
        else {
            return Err(self.invalid(format_args!("Invalid menu order")));
        };
        let mut seen = 0u32;
        for (row, n) in menus.elements().enumerate() {
            let Some(i) = n
                .integer()
                .and_then(|v| usize::try_from(v).ok())
                .filter(|&v| v < MENUS.len() && seen & (1 << v) == 0)
            else {
                return Err(self.invalid(format_args!("Invalid menu order")));
            };
            seen |= 1 << i;
            self.list_layout(g.menu(i), format_args!("pages.menus[{row}]"))?;
        }
        self.bar(
            g.launcher(),
            88,
            format_args!("pages.home.regions.full_remote"),
        )?;
        self.home_ring(&g.home(), format_args!("pages.home"))?;
        self.ring(
            &g.favorites(),
            format_args!("pages.favorites"),
            false,
            false,
        )?;
        self.scene_tiles(&g)?;
        self.ring(&g.handsets(), format_args!("pages.handsets"), true, false)?;
        self.keypad(&g)?;
        self.ring(&g.receiver(), format_args!("pages.receiver"), false, false)?;
        self.ring(&g.remote(), format_args!("pages.remote"), false, false)?;
        self.ring(&g.step(), format_args!("pages.step"), false, true)?;
        self.bar(g.back(), 88, format_args!("pages.network.regions.back"))?;
        self.nav(g.observer(), 137, false, "pages.observer.regions.bottom")?;
        if let Some(overrides) = doc.get("overrides") {
            if overrides.kind() != Kind::Object {
                return Err(self.invalid(format_args!("Invalid Home overrides")));
            }
            for (id, buttons) in overrides.members() {
                if buttons.kind() != Kind::Array || buttons.count() != 4 {
                    return Err(self.invalid(format_args!(
                        "Invalid Home ring at pages.home.by_scene.{id}"
                    )));
                }
                let mut home = g.home();
                for (slot, n) in home.keys.iter_mut().zip(buttons.elements()) {
                    *slot = key(n).ok_or_else(|| {
                        self.invalid(format_args!("Invalid key at pages.home.by_scene.{id}"))
                    })? as i32;
                }
                self.home_ring(&home, format_args!("pages.home.by_scene.{id}"))?;
            }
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
            keys: [
                Key::None as i32,
                Key::Scenes as i32,
                Key::Previous as i32,
                Key::Next as i32,
            ],
        };
        assert!(w.home_ring(&ring, format_args!("pages.home")).is_ok());
        ring.keys[0] = Key::Settings as i32;
        assert!(
            w.home_ring(&ring, format_args!("pages.home.by_scene.tv"))
                .is_err()
        );
        assert_eq!(
            w.written(),
            b"Sector overlaps top at pages.home.by_scene.tv.regions.right"
        );
        ring.keys[1] = Key::None as i32;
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

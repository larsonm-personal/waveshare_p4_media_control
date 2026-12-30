//! Cross-page geometry validation. Validate the resolved layout, including
//! defaults, hidden controls and each scene's changes to the Home ring.
mod input;
use super::{ResultDoc, Writer};
use core::fmt;
pub(super) use input::Layout;
use puck_dial::{
    gestures::RADIUS,
    model::{
        At, Circle, HOME_SLOTS, HUB, KEYPAD_SLOTS, Key, KeypadBindings, ListGeometry, Rect,
        RingRegions, SceneBindings, Sector, TILE_SLOTS, ViewerLayout,
    },
};

/// The step page has no side buttons. The reader and validator must
/// agree which sectors exist, even when an action is hidden.
#[derive(Clone, Copy)]
enum RingKind {
    Buttons,
    Tiles,
    Step,
}

impl RingKind {
    fn names(self) -> [Option<&'static str>; 4] {
        match self {
            Self::Buttons => HOME_SLOTS.map(Some),
            Self::Tiles => TILE_SLOTS.map(Some),
            Self::Step => [Some(HOME_SLOTS[0]), None, Some(HOME_SLOTS[2]), None],
        }
    }

    fn min_center(self) -> i32 {
        match self {
            Self::Tiles => 76,
            Self::Buttons | Self::Step => HUB,
        }
    }

    fn fits(self, sector: Sector) -> bool {
        let Sector(inner, outer, start, end) = sector;
        if inner < 0 || outer > RADIUS || !(0..360).contains(&start) || !(0..360).contains(&end) {
            return false;
        }
        let sweep = (end - start).rem_euclid(360);
        match self {
            Self::Tiles => sector.tile_edge() - inner >= 90 && sweep >= 50,
            Self::Buttons | Self::Step => sector.thickness() >= 44 && sweep >= 30,
        }
    }
}

impl Writer<'_> {
    fn bar(&mut self, bar: Rect, width: i32, at: fmt::Arguments<'_>) -> ResultDoc {
        let Rect(_, _, w, h) = bar;
        if w < width || h < 44 || w % 2 != 0 || h % 2 != 0 || !bar.on_dial() {
            return Err(self.invalid(format_args!(
                "Use even sizes and keep the entire bar on screen at {at}"
            )));
        }
        Ok(())
    }

    fn ring(
        &mut self,
        kind: RingKind,
        regions: &RingRegions,
        keys: [Key; 4],
        path: fmt::Arguments<'_>,
    ) -> ResultDoc {
        if !(kind.min_center()..=RADIUS).contains(&regions.center) {
            return Err(self.invalid(format_args!(
                "Center too small for the readout at {path}.regions.center"
            )));
        }
        let names = kind.names();
        for (i, slot) in names.iter().enumerate() {
            let Some(name) = slot else { continue };
            let sector = regions.sectors[i];
            if !kind.fits(sector) {
                return Err(self.invalid(format_args!("Sector too small at {path}.regions.{name}")));
            }
            // Only an explicit "none" releases space. A disabled action may return.
            if keys[i] == Key::None {
                continue;
            }
            if sector.0 < regions.center {
                return Err(self.invalid(format_args!(
                    "Sector overlaps the center at {path}.regions.{name}"
                )));
            }
            for (j, prior) in names[..i].iter().enumerate() {
                let Some(prior) = prior else { continue };
                if keys[j] != Key::None && sector.crosses(regions.sectors[j]) {
                    return Err(self.invalid(format_args!(
                        "Sector overlaps {prior} at {path}.regions.{name}"
                    )));
                }
            }
        }
        Ok(())
    }

    fn home_ring(
        &mut self,
        regions: &RingRegions,
        keys: [Key; 4],
        path: fmt::Arguments<'_>,
    ) -> ResultDoc {
        if !keys.contains(&Key::Scenes) {
            return Err(self.invalid(format_args!(
                "Keep a scenes button on the Home ring at {path}"
            )));
        }
        self.ring(RingKind::Buttons, regions, keys, path)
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
    fn scene_tiles(&mut self, scenes: &SceneBindings) -> ResultDoc {
        self.ring(
            RingKind::Tiles,
            &scenes.regions,
            scenes.tiles,
            format_args!("pages.scenes"),
        )?;
        self.nav(
            scenes.top_bar,
            scenes.regions.center,
            true,
            "pages.scenes.regions.top",
        )?;
        self.nav(
            scenes.bottom_bar,
            scenes.regions.center,
            false,
            "pages.scenes.regions.bottom",
        )?;
        for (i, name) in TILE_SLOTS.iter().enumerate() {
            if scenes.tiles[i] == Key::None {
                continue;
            }
            let p = scenes.regions.sectors[i].tile_label();
            let icon = Circle(p.x, p.y, 32);
            if scenes.top_bar.touches(&icon) || scenes.bottom_bar.touches(&icon) {
                return Err(self.invalid(format_args!(
                    "Tile under navigation at pages.scenes.regions.{name}"
                )));
            }
        }
        Ok(())
    }
    fn keypad(&mut self, pad: &KeypadBindings) -> ResultDoc {
        let path = "pages.keypad.regions";
        let (done, transport) = (pad.regions.done, pad.regions.transport);
        self.bar(done, 144, format_args!("{path}.done"))?;
        self.bar(transport, 144, format_args!("{path}.transport"))?;
        if done.overlaps(transport) {
            return Err(self.invalid(format_args!("Overlapping bars at {path}")));
        }
        for (i, c) in pad.regions.circles.iter().enumerate() {
            let name = KEYPAD_SLOTS[i];
            if c.2 < 30 || !c.on_dial() {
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
                if pad.keys[j] != Key::None && c.touches(*p) {
                    return Err(self.invalid(format_args!(
                        "Circle overlaps {} at {path}.{name}",
                        KEYPAD_SLOTS[j]
                    )));
                }
            }
        }
        Ok(())
    }

    fn viewer(&mut self, viewer: &ViewerLayout) -> ResultDoc {
        let path = "pages.handset.regions";
        let ViewerLayout {
            left,
            right,
            feedback,
            track,
            header_height,
            title,
            ..
        } = *viewer;
        self.bar(left, 88, format_args!("{path}.left"))?;
        self.bar(right, 88, format_args!("{path}.right"))?;
        self.bar(feedback, 144, format_args!("{path}.feedback"))?;
        self.bar(track, 4, format_args!("{path}.track"))?;
        let edge = header_height - RADIUS;
        if !(44..=RADIUS).contains(&header_height)
            || left.bottom() > edge
            || right.bottom() > edge
            || left.overlaps(right)
        {
            return Err(self.invalid(format_args!(
                "Keep both buttons separate and inside the header at {path}"
            )));
        }
        let At(x, y, w) = title;
        let title = Rect(x, y, w, 22);
        if w != 0
            && (w < 0
                || !title.on_dial()
                || title.bottom() > edge
                || title.overlaps(left)
                || title.overlaps(right))
        {
            return Err(self.invalid(format_args!(
                "Keep the title clear of buttons in the header at pages.handset.readouts.title"
            )));
        }
        if track.2 > 16 || track.0.abs() - track.2 / 2 - 1 < 150 || track.top() < edge {
            return Err(self.invalid(format_args!(
                "Use a narrow track along either edge below the header at {path}"
            )));
        }
        if feedback.top() < edge || feedback.overlaps(track) {
            return Err(self.invalid(format_args!(
                "Keep feedback clear of the header and scroll track at {path}"
            )));
        }
        Ok(())
    }
    fn list_layout(&mut self, list: ListGeometry, path: fmt::Arguments<'_>) -> ResultDoc {
        self.bar(list.exit, 144, format_args!("{path}.list.exit"))?;
        if !(316..=344).contains(&list.width)
            || !(54..=66).contains(&list.height)
            || list.y.abs() > 16
            || list.width % 2 != 0
            || list.height % 2 != 0
            || list.top() < -146
            || list.bottom() + 6 > list.exit.top()
        {
            return Err(self.invalid(format_args!(
                "Use even sizes and keep the list clear of the title and exit at {path}"
            )));
        }
        Ok(())
    }
    pub(super) fn geometry(&mut self, layout: &Layout, scenes: &[&str]) -> ResultDoc {
        let g = &*layout.bindings;
        self.viewer(&g.layout.handset)?;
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
        self.home_ring(&g.home.regions, g.home.ring, format_args!("pages.home"))?;
        self.ring(
            RingKind::Buttons,
            &g.favorites.regions,
            g.favorites.ring,
            format_args!("pages.favorites"),
        )?;
        self.scene_tiles(&g.scenes)?;
        self.ring(
            RingKind::Tiles,
            &g.handsets.regions,
            g.handsets.tiles,
            format_args!("pages.handsets"),
        )?;
        self.keypad(&g.keypad)?;
        self.ring(
            RingKind::Buttons,
            &g.receiver.regions,
            g.receiver.ring,
            format_args!("pages.receiver"),
        )?;
        self.ring(
            RingKind::Buttons,
            &g.remote.regions,
            [
                Key::ControlShield,
                g.remote.right,
                g.remote.bottom,
                g.remote.left,
            ],
            format_args!("pages.remote"),
        )?;
        self.ring(
            RingKind::Step,
            &g.step.regions,
            [g.step.cancel, Key::None, g.step.bottom, Key::None],
            format_args!("pages.step"),
        )?;
        self.bar(
            g.network.bar,
            88,
            format_args!("pages.network.regions.back"),
        )?;
        self.nav(g.observer.bar, HUB, false, "pages.observer.regions.bottom")?;
        for edits in &layout.actions.by_scene {
            if edits.ring.iter().all(Option::is_none) {
                continue;
            }
            let id = scenes[edits.scene];
            let mut keys = g.home.ring;
            for (i, change) in edits.ring.iter().enumerate() {
                if let Some(binding) = change {
                    keys[i] = binding.key(i);
                }
            }
            self.home_ring(
                &g.home.regions,
                keys,
                format_args!("pages.home.by_scene.{id}"),
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn step_accepts_only_top_and_bottom() {
        let mut bytes = [0; 128];
        let mut writer = Writer::new(&mut bytes);
        let mut regions = RingRegions::default();
        let keys = [Key::CancelStep, Key::None, Key::Quieter, Key::None];
        regions.sectors[1] = Sector::default();
        regions.sectors[3] = Sector::default();
        assert!(
            writer
                .ring(RingKind::Step, &regions, keys, format_args!("pages.step"))
                .is_ok()
        );
        assert!(
            writer
                .ring(
                    RingKind::Buttons,
                    &regions,
                    keys,
                    format_args!("pages.home")
                )
                .is_err()
        );
        assert_eq!(
            writer.written(),
            b"Sector too small at pages.home.regions.right"
        );
    }

    #[test]
    fn hidden_slots_release_space_until_a_scene_needs_them() {
        let mut bytes = [0u8; 128];
        let mut w = Writer::new(&mut bytes);
        let regions = RingRegions {
            center: HUB,
            sectors: [
                Sector(137, 233, 315, 45),
                Sector(137, 233, 315, 135),
                Sector(137, 233, 135, 225),
                Sector(137, 233, 225, 315),
            ],
        };
        let mut keys = [Key::None, Key::Scenes, Key::Previous, Key::Next];
        assert!(
            w.home_ring(&regions, keys, format_args!("pages.home"))
                .is_ok()
        );
        keys[0] = Key::Settings;
        assert!(
            w.home_ring(&regions, keys, format_args!("pages.home.by_scene.tv"))
                .is_err()
        );
        assert_eq!(
            w.written(),
            b"Sector overlaps top at pages.home.by_scene.tv.regions.right"
        );
        keys[1] = Key::None;
        assert!(
            w.home_ring(&regions, keys, format_args!("pages.home.by_scene.tv"))
                .is_err()
        );
        assert_eq!(
            w.written(),
            b"Keep a scenes button on the Home ring at pages.home.by_scene.tv"
        );
    }
}

//! Ring buttons share colors and captions across the main pages and remote.
use super::*;

impl Page<'_> {
    pub(super) fn playback_label(&self, key: Key) -> Key {
        if key != Key::Play || !self.face.playback_known {
            key
        } else if self.face.playing {
            Key::PauseOnly
        } else {
            Key::PlayOnly
        }
    }

    // Capture availability once for both hit testing and painting. Hub and
    // sectors must retain their priority even during a controls-only pass.
    pub(super) fn ring(
        &self,
        p: &mut Paint<'_>,
        ring: &model::Ring,
        hub: Key,
        controls_only: bool,
        alongside: bool,
    ) {
        p.hub(hub, ring.regions.center);
        let active = ring.ring.map(|key| self.face.enabled_key(key));
        for (key, sector) in active.into_iter().zip(ring.regions.sectors) {
            if key != Key::None {
                p.hit(key, sector.zone());
            }
        }
        if controls_only {
            return;
        }
        for (i, sector) in ring.regions.sectors.into_iter().enumerate() {
            self.ring_button(p, sector, ring.ring[i], active[i], alongside);
        }
    }

    /// Equipment can display an explanation for a blocked action. A
    /// missing scene or infrared assignment leaves its sector blank.
    fn ring_shortcut(
        &self,
        p: &mut Paint<'_>,
        Point { x, y }: Point,
        key: Key,
        enabled: bool,
        ink: Ink,
    ) -> bool {
        let accent = self.theme.accent;
        let width = if x == 0 { 164 } else { 68 };
        let mut label = |dy, w, parts: &[&str], px, color| {
            p.text(At(x, y + dy, w), parts, Font::new(px, color))
        };
        if let Some(slot) = key.equipment_slot() {
            if let Some(reason) = self.face.equipment_block[slot] {
                label(-11, 82, &[reason], 14, ink);
            } else {
                label(-11, 68, &[glyphs::SETTINGS], 16, ink);
            }
            label(12, width, &[&self.face.active_ring().labels[slot]], 14, ink);
            return true;
        }
        if enabled && let Some(slot) = key.scene_slot() {
            label(-12, 68, &[glyphs::LIST], 20, accent);
            label(
                14,
                width,
                &[&self.face.scene_tiles[slot].label],
                14,
                self.theme.text,
            );
            return true;
        }
        if enabled && let Some(slot) = key.ir_slot() {
            label(-12, 68, &["IR"], 16, accent);
            label(
                12,
                width,
                &[&self.face.active_ring().labels[slot]],
                14,
                self.theme.text,
            );
            return true;
        }
        false
    }

    pub(super) fn ring_button(
        &self,
        p: &mut Paint<'_>,
        region: Sector,
        key: Key,
        active: Key,
        alongside: bool,
    ) {
        if key == Key::None {
            return;
        }
        let enabled = active != Key::None;
        let bg = if key == Key::Mute && self.face.muted {
            0x462624
        } else if active == Key::Scenes {
            self.theme.highlight.unwrap_or(0x133332)
        } else {
            self.theme.button.unwrap_or(0x18232d)
        };
        p.ring_button(region, bg);
        let point = region.ring_label();
        let ink = if enabled { self.theme.text } else { 0x586b79 };
        if self.ring_shortcut(p, point, key, enabled, ink) {
            return;
        }
        let Point { x, y } = point;
        let offset = if alongside && x == 0 && y < 0 {
            if self.face.pages.remote_button.0 > 0 {
                -46
            } else {
                46
            }
        } else {
            0
        };
        let accent = self.theme.accent;
        let mut label = |dy, w, parts: &[&str], px, color| {
            p.text(At(x, y + dy, w), parts, Font::new(px, color))
        };
        match key {
            Key::Mute => {
                let (icon, ink) = if self.face.muted {
                    (glyphs::MUTE, self.theme.warning)
                } else {
                    (glyphs::VOLUME_MAX, ink)
                };
                p.text(At(x + offset, y, 100), &[icon], Font::new(32, ink));
            }
            Key::Favorites if x == 0 => p.text(
                At(x + offset, y, 118),
                &["Favorites"],
                Font::new(20, accent),
            ),
            Key::Favorites => label(0, 76, &["Favorites"], 14, accent),
            Key::Scenes if x == 0 => label(0, 160, &[glyphs::LIST, "  Scenes"], 20, accent),
            Key::Scenes => {
                label(-12, 68, &[glyphs::LIST], 22, accent);
                label(14, 68, &["Scenes"], 14, accent);
            }
            Key::NavHome | Key::NavBack => {
                label(-11, 68, &["Player"], 14, ink);
                label(
                    11,
                    68,
                    &[if key == Key::NavHome { "Home" } else { "Back" }],
                    14,
                    ink,
                );
            }
            Key::PlayerKeypad if x == 0 => label(0, 164, &["Player keypad"], 20, ink),
            Key::PlayerKeypad => {
                label(-11, 68, &["Player"], 14, ink);
                label(11, 68, &["keypad"], 14, ink);
            }
            Key::Settings => label(0, 68, &[glyphs::SETTINGS], 28, ink),
            Key::PlayOnly | Key::PauseOnly | Key::Play => match self.playback_label(key) {
                Key::Play => label(0, 68, &[glyphs::PLAY, " ", glyphs::PAUSE], 28, ink),
                Key::PauseOnly => label(0, 68, &[glyphs::PAUSE], 28, ink),
                _ => label(0, 68, &[glyphs::PLAY], 28, ink),
            },
            Key::Previous => label(0, 68, &[glyphs::PREV], 28, ink),
            Key::Next => label(0, 68, &[glyphs::NEXT], 28, ink),
            Key::ScreenOff if x == 0 => label(0, 172, &["Screen off"], 20, accent),
            Key::ScreenOff => {
                label(-11, 76, &["Screen"], 16, accent);
                label(11, 76, &["off"], 16, accent);
            }
            Key::Quieter => label(0, 68, &[glyphs::MINUS], 28, ink),
            Key::Louder => label(0, 68, &[glyphs::PLUS], 28, ink),
            _ => (),
        }
    }
}

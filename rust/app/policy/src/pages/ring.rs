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

    pub(super) fn ring_targets(&self, p: &mut Paint<'_>, ring: &model::Ring, hub: Key) {
        p.hub(hub, ring.regions.center);
        for (&key, &region) in ring.ring.iter().zip(&ring.regions.sectors) {
            let key = self.face.enabled_key(key);
            if key != Key::None {
                p.hit(key, region.zone());
            }
        }
    }

    pub(super) fn ring(&self, p: &mut Paint<'_>, ring: &model::Ring, alongside: bool) {
        for (&key, &region) in ring.ring.iter().zip(&ring.regions.sectors) {
            self.ring_button(p, region, key, self.face.enabled_key(key), alongside);
        }
    }

    pub(super) fn ring_button(
        &self,
        p: &mut Paint<'_>,
        region: Sector,
        k: Key,
        active: Key,
        alongside: bool,
    ) {
        if k == Key::None {
            return;
        }
        let enabled = active != Key::None;
        let bg = if k == Key::Mute && self.face.muted {
            0x462624
        } else if active == Key::Scenes {
            self.theme.highlight.unwrap_or(0x133332)
        } else {
            self.theme.button.unwrap_or(0x18232d)
        };
        p.arc(
            region.edge(),
            region.thickness(),
            region.start(),
            region.end(),
            bg,
        );
        let Point { x, y } = region.label();
        let ink = if enabled { self.theme.text } else { 0x586b79 };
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
        if let Some(slot) = k.equipment_slot() {
            if let Some(reason) = self.face.equipment_block[slot] {
                label(-11, 82, &[reason], 14, ink);
            } else {
                label(-11, 68, &[glyphs::SETTINGS], 16, ink);
            }
            label(
                12,
                if x == 0 { 164 } else { 68 },
                &[&self.face.active_ring().labels[slot]],
                14,
                ink,
            );
            return;
        }
        if enabled && let Some(slot) = k.scene_slot() {
            label(-12, 68, &[glyphs::LIST], 20, accent);
            label(
                14,
                if x == 0 { 164 } else { 68 },
                &[&self.face.scene_tiles[slot].label],
                14,
                self.theme.text,
            );
            return;
        }
        if enabled && let Some(slot) = k.ir_slot() {
            label(-12, 68, &["IR"], 16, accent);
            label(
                12,
                if x == 0 { 164 } else { 68 },
                &[&self.face.active_ring().labels[slot]],
                14,
                self.theme.text,
            );
            return;
        }
        match k {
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
                    &[if k == Key::NavHome { "Home" } else { "Back" }],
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
            Key::PlayOnly | Key::PauseOnly | Key::Play => match self.playback_label(k) {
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

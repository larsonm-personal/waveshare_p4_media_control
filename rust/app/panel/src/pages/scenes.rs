use super::*;

impl Page<'_> {
    pub(super) fn favorites_page(&self, p: &mut Paint<'_>, only: bool) {
        let ring = &self.face.pages.favorites;
        let layout = &self.face.pages.layout.favorites;
        self.ring(p, ring, ring.center, only, false);
        if only {
            return;
        }
        p.circle(
            ring.regions.center - 5,
            self.theme.background.unwrap_or(0x0d171f),
            Some(self.theme.border.unwrap_or(0x273944)),
        );
        p.text(
            layout.heading,
            &[&layout.title],
            Font::new(20, self.theme.text),
        );
        p.text(
            At(0, 0, 220),
            &[glyphs::LEFT, "   ", &layout.back],
            Font::new(24, self.theme.accent),
        );
        p.text(
            layout.notice,
            &[&self.face.notice],
            Font::new(
                16,
                if self.face.warning {
                    self.theme.warning
                } else {
                    self.theme.secondary
                },
            ),
        );
    }

    fn tile(&self, p: &mut Paint<'_>, s: Sector, tile: &model::SceneTile) {
        use model::Scene;
        let (icon, color) = match tile.icon {
            Scene::Disc => (glyphs::VIDEO, 0x8fc9ff),
            Scene::Shield => (glyphs::PLAY, self.theme.accent),
            Scene::Roku => (glyphs::IMAGE, 0xd1b0ff),
            Scene::Phone => (glyphs::BLUETOOTH, 0xffc886),
            Scene::Off => (glyphs::LIST, self.theme.secondary),
        };
        let selected = tile.selected;
        let fill = if selected {
            self.theme.highlight.unwrap_or(0x20373e)
        } else {
            self.theme.button.unwrap_or(0x16212b)
        };
        let Point { x, y } = p.tile(s, fill, color);
        p.text(At(x, y - 18, 90), &[icon], Font::new(36, color));
        p.text(
            At(x, y + 28, 130),
            &[&tile.label],
            self.caption(self.theme.text),
        );
        if selected {
            p.text(At(x + 40, y - 18, 32), &[glyphs::OK], Font::new(16, color));
        }
    }

    fn scene_hub(&self, actions: &model::SceneBindings) -> Key {
        if self.face.scene_pending {
            actions.cancel
        } else if actions.center != Key::Off {
            Key::None
        } else if self.face.can_retry_off {
            actions.retry
        } else if self.face.can_turn_off {
            Key::Off
        } else {
            Key::None
        }
    }

    pub(super) fn scenes_page(&self, p: &mut Paint<'_>, only: bool) {
        let actions = &self.face.pages.scenes;
        let bars = [
            (actions.top_bar, actions.top),
            (actions.bottom_bar, actions.bottom),
        ];
        // Split the drawing, but keep the full Settings hit area behind
        // Preview. Both rectangles exclude their edges, so splitting both
        // hit areas would send a tap on the seam to the scene underneath.
        let mut draw_bars = bars;
        let preview = if self.face.has_scene_preview {
            draw_bars
                .iter_mut()
                .find(|(_, k)| *k == Key::Settings)
                .map(|(bar, _)| {
                    let Rect(x, y, w, h) = *bar;
                    let left = x - w / 2;
                    let gear = 52.min(w / 3);
                    let width = w - gear;
                    *bar = Rect(left + width + gear / 2, y, gear, h);
                    Rect(left + width / 2, y, width, h)
                })
        } else {
            None
        };
        if let Some(r) = preview {
            p.hit(Key::PreviewScenes, r.zone());
        }
        // Navigation is above the tiles. Reserve even disabled bars and hub.
        for (r, k) in bars {
            p.hit(k, r.zone())
        }
        let hub = self.scene_hub(actions);
        p.hub(hub, actions.regions.center);
        for (&key, &sector) in actions.tiles.iter().zip(&actions.regions.sectors) {
            let Some(index) = key.scene_slot() else {
                continue;
            };
            let tile = &self.face.scene_tiles[index];
            if !tile.label.is_empty() {
                p.hit(key, sector.zone());
                if !only {
                    self.tile(p, sector, tile);
                }
            }
        }
        if only {
            return;
        }
        if let Some(r) = preview {
            self.navigation_bar(p, r, &["Preview"]);
        }
        for (r, k) in draw_bars {
            let parts = if k == Key::Home {
                [glyphs::HOME, "   Home"]
            } else if preview.is_some() {
                [glyphs::SETTINGS, ""]
            } else {
                [glyphs::SETTINGS, "   Settings"]
            };
            self.navigation_bar(p, r, &parts);
        }
        p.circle(
            actions.regions.center,
            self.theme.background.unwrap_or(0x0b1117),
            Some(self.theme.border.unwrap_or(0x293743)),
        );
        if matches!(hub, Key::CancelScene | Key::RetryOff) {
            p.text(
                At(0, -31, 121),
                &[&self.face.notice],
                self.label(self.theme.text),
            );
            p.text(
                At(0, -6, 128),
                &[&self.face.detail],
                Font::new(16, self.theme.warning),
            );
            p.box_at(
                Rect(-57, 13, 114, 36),
                self.corner(18),
                self.theme.highlight.unwrap_or(0x143c38),
                None,
            );
            let label = if hub == Key::CancelScene {
                ["", "Cancel"]
            } else {
                [glyphs::REFRESH, "  Retry off"]
            };
            p.text(At(0, 31, 108), &label, Font::new(16, self.theme.accent));
        } else if hub != Key::Off && !self.face.notice.is_empty() {
            let icon = if self.face.warning {
                glyphs::WARNING
            } else {
                glyphs::REFRESH
            };
            p.text(At(0, -30, 80), &[icon], Font::new(22, self.status_ink()));
            p.text(
                At(0, 3, 132),
                &[&self.face.notice],
                self.label(self.theme.text),
            );
            p.text(
                At(0, 29, 118),
                &[&self.face.detail],
                Font::new(16, self.status_ink()),
            );
        } else {
            let (icon, label, ink) = if hub == Key::Off {
                (glyphs::POWER, "All off", self.theme.warning)
            } else {
                (glyphs::LIST, "Scenes", self.theme.accent)
            };
            p.text(At(0, -17, 80), &[icon], Font::new(28, ink));
            p.text(At(0, 21, 120), &[label], self.label(self.theme.text));
        }
    }
}

use super::*;

impl Page<'_> {
    fn toast_box(&self, p: &mut Paint<'_>, message: &str) {
        if message.is_empty() {
            return;
        }
        let b = self.face.pages.layout.handset.feedback;
        p.box_at(
            b.bounds(),
            self.corner(18),
            self.theme.background.unwrap_or(0x0b1117),
            Some(self.theme.accent),
        );
        p.text(
            At(b.0, b.1, b.2 - 16),
            &[message],
            self.label(self.theme.text),
        );
    }
    pub(super) fn picker(&self, p: &mut Paint<'_>, only: bool, overlay: &model::Overlay) {
        let actions = &self.face.pages.handsets;
        let layout = &self.face.pages.layout.handsets;
        p.hub(actions.center, actions.regions.center);
        for (&k, &region) in actions.tiles.iter().zip(&actions.regions.sectors) {
            if k == Key::None {
                continue;
            }
            p.hit(k, region.zone());
            if only {
                continue;
            }
            let Some(slot) = k.handset_slot() else {
                continue;
            };
            let assigned = overlay.installed[slot];
            let role = &layout.roles[slot];
            let Point { x, y } = region.tile_label();
            let edge = region.tile_edge();
            let color = if assigned {
                self.theme.accent
            } else {
                0x53636e
            };
            let fill = if assigned {
                self.theme.button.unwrap_or(0x18232d)
            } else {
                0x10171d
            };
            p.arc(
                edge,
                edge - region.0 - 4,
                region.start(),
                region.end(),
                fill,
            );
            p.arc(edge, 4, region.start(), region.end(), color);
            let icon = match role.icon.as_str() {
                "volume" => glyphs::VOLUME_MAX,
                "image" => glyphs::IMAGE,
                "video" => glyphs::VIDEO,
                _ => glyphs::PLAY,
            };
            let (icon, px) = if assigned {
                (icon, 32)
            } else {
                (layout.missing.as_str(), 16)
            };
            p.text(At(x, y - 20, 90), &[icon], Font::new(px, color));
            p.text(
                At(x, y + 24, 134),
                &[&role.label],
                self.caption(if assigned { self.theme.text } else { color }),
            );
        }
        if only {
            return;
        }
        p.circle(
            actions.regions.center,
            self.theme.highlight.unwrap_or(0x143c38),
            Some(self.theme.accent),
        );
        p.text(
            At(0, -14, 70),
            &[glyphs::LEFT],
            Font::new(22, self.theme.accent),
        );
        p.text(At(0, 15, 126), &[&layout.back], self.label(self.theme.text));
        self.toast_box(p, &overlay.feedback);
    }

    pub(super) fn handset(&self, p: &mut Paint<'_>, only: bool, overlay: &model::Overlay) {
        if only {
            return;
        }
        let actions = &self.face.pages.handset;
        let layout = &self.face.pages.layout.handset;
        let Rect(x, y, w, h) = overlay.bounds;
        if overlay.slot != 0 {
            p.0.put(Draw::Image(
                Rect(x - RADIUS, y - RADIUS, w, h),
                overlay.slot,
                self.theme.accent,
            ));
        }
        let window = RADIUS * 2 - layout.header_height;
        let distance = overlay.max_y - overlay.min_y;
        if distance > 0 && window > 0 {
            let Rect(x, top, w, height) = layout.track.bounds();
            let length = (height - 2).max(14);
            let h = (length * window / (distance + window)).clamp(14, length);
            let travel = length - h;
            let offset = i64::from(overlay.max_y - y) * i64::from(travel) / i64::from(distance);
            p.box_at(Rect(x, top, w, height), w / 2, 0x071119, None);
            p.0.put(Draw::Thumb(
                Rect(x + 1, top + 1 + offset as i32, w - 2, h),
                travel,
                self.theme.accent,
            ));
        }
        p.box_at(
            Rect(-RADIUS, -RADIUS, RADIUS * 2, layout.header_height),
            0,
            self.theme.background.unwrap_or(0x0b1117),
            None,
        );
        for (b, k) in [(layout.left, actions.left), (layout.right, actions.right)] {
            p.box_at(
                b.bounds(),
                self.corner(20),
                self.theme.button.unwrap_or(0x152530),
                Some(self.theme.accent),
            );
            let at = At(b.0, b.1, b.2 - 8);
            let style = self.label(self.theme.accent);
            if k == Key::PageBack {
                p.text(at, &[glyphs::LEFT, " ", &layout.back], style);
            } else {
                p.text(at, &[&overlay.scale], style);
            }
        }
        p.text(
            layout.title,
            &[&overlay.title],
            Font::new(16, self.theme.text),
        );
        self.toast_box(p, &overlay.feedback);
    }
}

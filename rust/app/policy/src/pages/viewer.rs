use super::*;

impl Data<'_> {
    fn toast_box(&self, p: &mut Paint<'_>) {
        if self.toast().is_empty() {
            return;
        }
        let b = self.banner();
        p.box_at(
            b.bounds(),
            self.corner(18),
            self.background().unwrap_or(0x0b1117),
            Some(self.accent()),
        );
        p.text(
            At(b.0, b.1, b.2 - 16),
            &[self.toast()],
            self.label(self.text()),
        );
    }
    pub(super) fn picker(&self, p: &mut Paint<'_>, only: bool) {
        p.hub(self.hub(), self.center());
        for i in 0..4 {
            let k = self.key(i);
            if k == Key::None {
                continue;
            }
            let region = self.sector(i);
            p.hit(k, region.zone());
            if only {
                continue;
            }
            let slot = (k as usize).wrapping_sub(Key::ReceiverHandset as usize);
            if slot >= 4 {
                continue;
            }
            let assigned = self.assigned(slot);
            let Point { x, y } = region.tile_label();
            let edge = region.tile_edge();
            let color = if assigned { self.accent() } else { 0x53636e };
            let fill = if assigned {
                self.button().unwrap_or(0x18232d)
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
            let icon = match self.symbol(slot) {
                "volume" => self.icon_volume_max(),
                "image" => self.icon_image(),
                "video" => self.icon_video(),
                _ => self.icon_play(),
            };
            let (icon, px) = if assigned {
                (icon, 32)
            } else {
                (self.missing(), 16)
            };
            p.text(At(x, y - 20, 90), &[icon], font(px, color));
            p.text(
                At(x, y + 24, 134),
                &[self.role(slot)],
                self.caption(if assigned { self.text() } else { color }),
            );
        }
        if only {
            return;
        }
        p.circle(
            self.center(),
            self.highlight().unwrap_or(0x143c38),
            Some(self.accent()),
        );
        p.text(At(0, -14, 70), &[self.icon_left()], font(22, self.accent()));
        p.text(At(0, 15, 126), &[self.back()], self.label(self.text()));
        self.toast_box(p);
    }

    pub(super) fn handset(&self, p: &mut Paint<'_>, only: bool) {
        if only {
            return;
        }
        let Rect(x, y, w, h) = self.origin();
        if self.slot() != 0 {
            p.0.put(Draw::Image(
                Rect(x - RADIUS, y - RADIUS, w, h),
                self.slot(),
                self.accent(),
            ));
        }
        let window = RADIUS * 2 - self.header_height();
        let distance = self.maximum() - self.minimum();
        if distance > 0 && window > 0 {
            let Rect(x, top, w, height) = self.at_track().bounds();
            let length = (height - 2).max(14);
            let h = (length * window / (distance + window)).clamp(14, length);
            let travel = length - h;
            let offset = i64::from(self.maximum() - y) * i64::from(travel) / i64::from(distance);
            p.box_at(Rect(x, top, w, height), w / 2, 0x071119, None);
            p.0.put(Draw::Thumb(
                Rect(x + 1, top + 1 + offset as i32, w - 2, h),
                travel,
                self.accent(),
            ));
        }
        p.box_at(
            Rect(-RADIUS, -RADIUS, RADIUS * 2, self.header_height()),
            0,
            self.background().unwrap_or(0x0b1117),
            None,
        );
        for (b, k) in [
            (self.at_left(), self.left()),
            (self.at_right(), self.right()),
        ] {
            p.box_at(
                b.bounds(),
                self.corner(20),
                self.button().unwrap_or(0x152530),
                Some(self.accent()),
            );
            let at = At(b.0, b.1, b.2 - 8);
            let style = self.label(self.accent());
            if k == Key::PageBack {
                p.text(at, &[self.icon_left(), " ", self.back()], style);
            } else {
                p.text(at, &[self.scale()], style);
            }
        }
        p.text(self.at_title(), &[self.role_label()], font(16, self.text()));
        self.toast_box(p);
    }
}

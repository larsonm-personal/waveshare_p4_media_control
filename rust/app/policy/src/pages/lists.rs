use super::*;

impl Data<'_> {
    pub(super) fn menu(&self, p: &mut Paint<'_>, only: bool) {
        let smooth = self.kind == Kind::Choices;
        let h = self.list_height();
        let first = (self.position() / 60) as usize;
        let offset = self.position() % 60 * h / 60;
        p.0.list_mode(h, smooth && !self.confirm(), self.confirm());
        p.hit(self.bottom(), self.exit().zone());
        let row_at = |i: usize| self.rows.item(if smooth { first + i } else { i });
        for i in 0..5 {
            let Some(row) = row_at(i) else { continue };
            if self.select()
                && row.opens
                && let Some(zone) = self.row_zone(i as i32, offset)
            {
                p.0.target(Key::read(Key::Row1 as i32 + i as i32), zone, row.local);
            }
        }
        if only {
            return;
        }
        let back = if self.bottom() == Key::CloseMenu {
            "Close"
        } else if smooth {
            self.back()
        } else {
            "Back"
        };
        self.list_frame(p, self.title(), back, false, self.confirm());
        if smooth {
            self.open_list(p, self.count());
            for i in 0..self.rows.count() {
                let y = self.row_center(p, i);
                if let Some(row) = self.rows.item(i) {
                    self.choice(p, i as i32, y, row);
                }
            }
            p.0.put(Draw::Row(0));
        } else {
            let w = self.list_width();
            for i in 0..4 {
                let top = self.list_top() + i * h;
                if i != 0 && first as i32 + i < self.count() {
                    p.box_at(
                        Rect(-w / 2, top, w, 1),
                        0,
                        self.border().unwrap_or(0x2b3b46),
                        None,
                    );
                }
                let y = top + h / 2;
                let row = row_at(i as usize).unwrap_or_default();
                p.text(
                    At(-10, y - 10, 286),
                    &[row.title],
                    self.label(self.text()).left(),
                );
                p.text(
                    At(-10, y + 13, 286),
                    &[row.note],
                    font(14, self.secondary()).left(),
                );
                if row.opens && self.select() {
                    p.text(
                        At(142, y, 24),
                        &[self.icon_right()],
                        font(16, self.accent()),
                    );
                }
            }
        }
    }

    fn choice(&self, p: &mut Paint<'_>, index: i32, y: i32, row: MenuRow<'_>) {
        if index == self.cursor() {
            p.box_at(
                Rect(-155, y - 26, 310, 52),
                self.corner(12),
                self.highlight().unwrap_or(0x102c2d),
                Some(self.accent()),
            );
        }
        if !self.settings_choices() {
            p.text(
                At(0, y - if row.note.is_empty() { 0 } else { 11 }, 292),
                &[row.title],
                self.label(self.text()),
            );
            if !row.note.is_empty() {
                p.text(At(0, y + 12, 292), &[row.note], font(16, self.accent()));
            }
        } else {
            let current = index == self.current();
            p.text(
                At(-47, y, 202),
                &[row.title],
                self.label(if current { self.accent() } else { self.text() })
                    .left(),
            );
            if current {
                p.text(
                    At(101, y, 94),
                    &["Current"],
                    font(16, self.accent()).right(),
                );
            }
        }
    }

    pub(super) fn network_page(&self, p: &mut Paint<'_>, only: bool) {
        p.0.inert();
        p.hit(self.bottom(), self.exit().zone());
        if only {
            return;
        }
        p.circle(
            227,
            self.background().unwrap_or(0x0d171f),
            Some(self.border().unwrap_or(0x273944)),
        );
        p.text(
            self.at_heading(),
            &[self.word_title()],
            font(24, self.accent()),
        );
        p.text(
            self.at_wifi(),
            &[self.word_wireless()],
            font(16, self.secondary()),
        );
        let At(x, y, w) = self.at_signal();
        if w > 0 && self.bars() >= 0 {
            let step = (w + 2) / 4;
            let left = x - (4 * step - 2) / 2;
            for i in 0..4 {
                let h = 6 + 4 * i;
                let ink = if i < self.bars() {
                    self.accent()
                } else {
                    self.track().unwrap_or(0x425864)
                };
                p.box_at(Rect(left + step * i, y + 9 - h, step - 2, h), 1, ink, None);
            }
        }
        let body = font(20, self.text());
        if self.info_ssid().is_empty() && self.info_hint().is_empty() {
            p.text(self.at_checking(), &[self.word_waiting()], body);
        } else {
            let ssid = if self.info_ssid().is_empty() {
                self.word_disconnected()
            } else {
                self.info_ssid()
            };
            p.text(self.at_ssid(), &[ssid], body);
            if self.info_ip().is_empty() {
                p.text(self.at_ip(), &[self.word_no_address()], body);
            } else {
                p.text(
                    self.at_ip(),
                    &[self.word_address(), "  ", self.info_ip()],
                    body,
                );
            }
        }
        let divider = |p: &mut Paint<'_>, At(x, y, w): At| {
            if w != 0 {
                p.box_at(
                    Rect(x - w / 2, y, w, 1),
                    0,
                    self.border().unwrap_or(0x2b3b46),
                    None,
                );
            }
        };
        divider(p, self.at_top_rule());
        if !self.info_hint().is_empty() {
            p.text(
                self.at_off(),
                &[self.word_disabled()],
                font(20, self.secondary()),
            );
            p.text(self.at_hint(), &[self.info_hint()], font(16, self.text()));
        } else if !self.info_webmin().is_empty() {
            p.text(
                self.at_instructions(),
                &[self.word_open()],
                font(16, self.secondary()),
            );
            p.text(
                self.at_webmin(),
                &[self.info_webmin()],
                font(20, self.accent()),
            );
            p.text(
                self.at_login(),
                &[self.word_sign_in()],
                font(16, self.text()),
            );
        }
        divider(p, self.at_bottom_rule());
        p.text(self.at_build(), &[self.stamp()], font(16, self.secondary()));
        self.exit_button(p, self.word_back());
    }
}

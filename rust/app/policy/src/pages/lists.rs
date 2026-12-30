//! Scrolling lists share geometry for hit-testing, row clips and scrollbars.
//! Browser rows arrive one window at a time. Choices and settings scroll
//! over a complete retained list.
use super::*;
use model::{ListGeometry, ListWindow, Restore};

impl ListGeometry {
    pub(super) fn row_zone(self, slot: i32, offset: i32) -> Option<Zone> {
        let half = self.width / 2;
        let y = self.top() + slot * self.height - offset;
        let top = y.max(self.top());
        let bottom = (y + self.height).min(self.bottom());
        (top < bottom).then_some(Zone::Row(
            Point { x: -half, y: top },
            Point { x: half, y: bottom },
        ))
    }
}

impl Page<'_> {
    pub(super) fn list_frame(&self, p: &mut Paint<'_>, title: &str, back: &str) {
        self.backdrop(p);
        let layout = self.face.list_layout();
        let geometry = layout.geometry;
        let confirm = self.face.restore == Restore::Confirm;
        let heading = if confirm || layout.title.is_empty() {
            title
        } else {
            &layout.title
        };
        let caption = if confirm || layout.exit_label.is_empty() {
            back
        } else {
            &layout.exit_label
        };
        let (icon, spacing) = if self.face.view == View::Settings && !confirm {
            (glyphs::SETTINGS, "   ")
        } else {
            ("", "")
        };
        p.text(
            At(0, -175, 246),
            &[icon, spacing, heading],
            Font::new(24, self.theme.accent),
        );
        let list = self.face.list;
        if !confirm && list.last() > 0 {
            let track = ListWindow::VISIBLE * geometry.height - 36;
            let thumb = (track * ListWindow::VISIBLE / list.count).max(10);
            let y = geometry.y - track / 2;
            let top = y + (track - thumb) * list.position() / list.limit();
            p.box_at(
                Rect(178, y, 5, track),
                2,
                self.theme.track.unwrap_or(0x2c414c),
                None,
            );
            p.0.put(Draw::Thumb(
                Rect(178, top, 5, thumb),
                track - thumb,
                self.theme.accent,
            ));
        }
        self.navigation_bar(p, geometry.exit, &[glyphs::LEFT, "   ", caption]);
    }

    pub(super) fn open_list(&self, p: &mut Paint<'_>) {
        let geometry = self.face.list_layout().geometry;
        let list = self.face.list;
        p.0.put(Draw::List(
            Rect(
                -geometry.width / 2,
                geometry.top(),
                geometry.width,
                ListWindow::VISIBLE * geometry.height,
            ),
            list.pixel_position(geometry.height),
            list.last() * geometry.height,
        ));
    }

    pub(super) fn row_center(&self, p: &mut Paint<'_>, i: usize) -> i32 {
        p.0.put(Draw::Row(i + 1));
        let geometry = self.face.list_layout().geometry;
        let y = geometry.top() + i as i32 * geometry.height
            - self.face.list.pixel_position(geometry.height);
        if i != 0 && y != geometry.top() {
            self.divider(p, geometry.width, y);
        }
        y + geometry.height / 2
    }

    fn divider(&self, p: &mut Paint<'_>, width: i32, y: i32) {
        p.box_at(
            Rect(-width / 2, y, width, 1),
            0,
            self.theme.border.unwrap_or(0x2b3b46),
            None,
        );
    }

    pub(super) fn menu(&self, p: &mut Paint<'_>, only: bool) {
        let geometry = self.face.list_layout().geometry;
        let actions = self.face.menu_bindings();
        let list = self.face.list;
        let confirm = self.face.restore == Restore::Confirm;
        let smooth = self.face.choice_list();
        p.0.list_mode(geometry.height, smooth && !confirm, confirm);
        p.hit(actions.back, geometry.exit.zone());
        if actions.select {
            let offset = list.pixel_offset(geometry.height);
            for (slot, key) in model::ROW_KEYS.into_iter().enumerate() {
                if let Some(row) = self.face.visible_row(slot)
                    && row.opens
                    && let Some(zone) = geometry.row_zone(slot as i32, offset)
                {
                    p.0.target(key, zone, row.local_only);
                }
            }
        }
        if only {
            return;
        }
        let (title, back) = if smooth {
            (&self.face.choices.title, self.face.choices.back.as_str())
        } else {
            (&self.face.menu.title, "Back")
        };
        let back = if actions.back == Key::CloseMenu {
            "Close"
        } else {
            back
        };
        self.list_frame(p, title, back);
        if smooth {
            self.open_list(p);
            for (i, row) in self.face.choices.rows.iter().enumerate() {
                let y = self.row_center(p, i);
                self.choice(p, i as i32, y, row);
            }
            p.0.put(Draw::Row(0));
        } else {
            for (i, row) in self.face.menu.rows.iter().enumerate() {
                let slot = i as i32;
                if slot != 0 && list.first + slot < list.count {
                    self.divider(p, geometry.width, geometry.top() + slot * geometry.height);
                }
                let y = geometry.center(slot);
                p.text(
                    At(-10, y - 10, 286),
                    &[&row.title],
                    self.label(self.theme.text).left(),
                );
                p.text(
                    At(-10, y + 13, 286),
                    &[&row.note],
                    Font::new(14, self.theme.secondary).left(),
                );
                if row.opens && actions.select {
                    p.text(
                        At(142, y, 24),
                        &[glyphs::RIGHT],
                        Font::new(16, self.theme.accent),
                    );
                }
            }
        }
    }

    fn choice(&self, p: &mut Paint<'_>, index: i32, y: i32, row: &model::Row) {
        if index == self.face.choices.cursor {
            p.box_at(
                Rect(-155, y - 26, 310, 52),
                self.corner(12),
                self.theme.highlight.unwrap_or(0x102c2d),
                Some(self.theme.accent),
            );
        }
        if self.face.view != View::Choices {
            p.text(
                At(0, y - if row.note.is_empty() { 0 } else { 11 }, 292),
                &[&row.title],
                self.label(self.theme.text),
            );
            if !row.note.is_empty() {
                p.text(
                    At(0, y + 12, 292),
                    &[&row.note],
                    Font::new(16, self.theme.accent),
                );
            }
        } else {
            let current = index == self.face.choices.current;
            p.text(
                At(-47, y, 202),
                &[&row.title],
                self.label(if current {
                    self.theme.accent
                } else {
                    self.theme.text
                })
                .left(),
            );
            if current {
                p.text(
                    At(101, y, 94),
                    &["Current"],
                    Font::new(16, self.theme.accent).right(),
                );
            }
        }
    }
}

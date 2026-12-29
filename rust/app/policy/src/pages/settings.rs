use super::*;
use Key as K;

const UNITS: i32 = crate::gestures::UNITS;
const CONFIRM: i32 = 2;
const SAVED: i32 = 2;
const FAILED: i32 = 3;

impl Data<'_> {
    fn settings_rows(&self) -> ([Key; 13], usize) {
        let mut rows = [K::None; 13];
        let mut n = 0;
        let mut append = |key| {
            if key != K::None && n < rows.len() {
                rows[n] = key;
                n += 1;
            }
        };
        for i in 0..8 {
            let section = self.sections(i);
            match section {
                K::DisplayRows => {
                    for j in 0..6 {
                        append(self.display(j));
                    }
                }
                K::Switches if self.has_switches() => append(section),
                K::Remotes if self.has_remotes() => append(section),
                K::Shortcuts if self.has_shortcuts() => append(section),
                K::PairEquipment if self.has_pairing() => append(section),
                K::NetworkInfo if self.network() => append(section),
                K::SaveDisplay if self.display_save() != 0 => append(section),
                K::RestoreDefaults if self.restore() != 0 => append(section),
                _ => (),
            }
        }
        (rows, n)
    }

    fn confirm_row(&self, rows: &[Key]) -> i32 {
        // The opening press must never be directly above its confirmation.
        let i = rows
            .iter()
            .position(|&k| k == K::RestoreDefaults)
            .unwrap_or(rows.len());
        let offset = i as i32 * UNITS - self.position();
        [2, 3, 0]
            .into_iter()
            .find(|&j| (offset - j * UNITS).abs() >= UNITS)
            .unwrap_or(0)
    }

    pub(super) fn list_position(&self) -> i32 {
        self.position().max(0).saturating_mul(self.list_height()) / UNITS
    }
    pub(super) fn list_top(&self) -> i32 {
        self.list_y() - 2 * self.list_height()
    }

    pub(super) fn exit_button(&self, p: &mut Paint<'_>, caption: &str) {
        self.navigation_bar(p, self.exit(), &[self.icon_left(), "   ", caption]);
    }

    pub(super) fn navigation_bar(&self, p: &mut Paint<'_>, b: Rect, caption: &[&str]) {
        p.box_at(
            b.bounds(),
            self.corner(b.3 / 2),
            self.highlight().unwrap_or(0x102c2d),
            Some(self.border().unwrap_or(0x37716b)),
        );
        p.text(At(b.0, b.1, b.2 - 12), caption, self.label(self.accent()));
    }

    pub(super) fn list_frame(
        &self,
        p: &mut Paint<'_>,
        title: &str,
        caption: &str,
        settings: bool,
        confirm: bool,
    ) {
        p.circle(
            227,
            self.background().unwrap_or(0x0d171f),
            Some(self.border().unwrap_or(0x273944)),
        );
        let heading = if confirm || self.list_title().is_empty() {
            title
        } else {
            self.list_title()
        };
        let caption = if confirm || self.list_exit_label().is_empty() {
            caption
        } else {
            self.list_exit_label()
        };
        let icon = if settings && !confirm {
            self.icon_settings()
        } else {
            ""
        };
        p.text(
            At(0, -175, 246),
            &[icon, if icon.is_empty() { "" } else { "   " }, heading],
            font(24, self.accent()),
        );
        if !confirm && self.count() > 4 {
            let track = 4 * self.list_height() - 36;
            let thumb = (track * 4 / self.count()).max(10);
            let y = self.list_y() - track / 2;
            let top = y + (track - thumb) * self.position() / ((self.count() - 4) * UNITS);
            p.box_at(
                Rect(178, y, 5, track),
                2,
                self.track().unwrap_or(0x2c414c),
                None,
            );
            p.0.put(Draw::Thumb(
                Rect(178, top, 5, thumb),
                track - thumb,
                self.accent(),
            ));
        }
        self.exit_button(p, caption);
    }

    pub(super) fn open_list(&self, p: &mut Paint<'_>, count: i32) {
        let w = self.list_width();
        let h = self.list_height();
        p.0.put(Draw::List(
            Rect(-w / 2, self.list_top(), w, 4 * h),
            self.list_position(),
            (count - 4).max(0) * h,
        ));
    }

    pub(super) fn row_center(&self, p: &mut Paint<'_>, i: usize) -> i32 {
        p.0.put(Draw::Row(i + 1));
        let h = self.list_height();
        let y = self.list_top() + i as i32 * h - self.list_position();
        if i != 0 && y != self.list_top() {
            let w = self.list_width();
            p.box_at(
                Rect(-w / 2, y, w, 1),
                0,
                self.border().unwrap_or(0x2b3b46),
                None,
            );
        }
        y + h / 2
    }

    pub(super) fn row_zone(&self, slot: i32, offset: i32) -> Option<Zone> {
        let w = self.list_width() / 2;
        let h = self.list_height();
        let first = self.list_top();
        let y = first + slot * h - offset;
        let bottom = (y + h).min(first + 4 * h);
        let top = y.max(first);
        (top < bottom).then_some(Zone::Row(
            Point { x: -w, y: top },
            Point { x: w, y: bottom },
        ))
    }

    fn restore_dialog(&self, p: &mut Paint<'_>, row: i32) {
        self.list_frame(p, "Restore defaults?", "Cancel", true, true);
        let stock = self.reset_stock_files();
        let y = self.list_y() + if row == 0 { self.list_height() } else { 0 };
        let (a, b, c) = if stock {
            (
                "Reset scenes and settings?",
                "Replace stock remote files?",
                "Pairings and private remotes stay.",
            )
        } else {
            (
                "Reset scenes, buttons,",
                "display and timing?",
                "Device connections stay saved.",
            )
        };
        p.text(At(0, y - 100, 304), &[a], self.label(self.text()));
        p.text(At(0, y - 72, 324), &[b], self.label(self.text()));
        p.text(At(0, y - 26, 344), &[c], font(16, self.secondary()));
        let y = self.list_top() + row * self.list_height() + self.list_height() / 2;
        p.box_at(
            Rect(-146, y - 24, 292, 48),
            self.corner(14),
            0x392427,
            Some(0x894839),
        );
        p.text(
            At(0, y, 280),
            &[self.icon_refresh(), "   Restore defaults"],
            self.label(self.warning()),
        );
    }

    fn setting(&self, p: &mut Paint<'_>, k: Key, y: i32) {
        match k {
            K::RestoreDefaults => {
                let text = if self.restore() == FAILED {
                    "Reset failed. Retry"
                } else {
                    self.word_restore()
                };
                p.text(At(0, y, 285), &[text], self.label(self.warning()));
                return;
            }
            K::SaveDisplay => {
                if self.display_save() == SAVED {
                    p.text(
                        At(0, y, 280),
                        &[self.icon_ok(), "   Display saved"],
                        self.label(self.accent()),
                    );
                } else {
                    let (fill, edge, icon, ink, caption) = if self.display_save() == FAILED {
                        (
                            0x392427,
                            0x894839,
                            self.icon_refresh(),
                            self.warning(),
                            "Save failed. Retry",
                        )
                    } else {
                        (
                            self.highlight().unwrap_or(0x102c2d),
                            self.border().unwrap_or(0x37716b),
                            self.icon_save(),
                            self.accent(),
                            self.word_save(),
                        )
                    };
                    p.box_at(
                        Rect(-146, y - 22, 292, 44),
                        self.corner(14),
                        fill,
                        Some(edge),
                    );
                    p.text(At(0, y, 278), &[icon, "   ", caption], self.label(ink));
                }
                return;
            }
            _ => (),
        }
        let title = match k {
            K::ScreenTimeout => self.word_screen(),
            K::SleepTimeout => self.word_sleep(),
            K::TimeDisplay => self.word_playback(),
            K::VolumeTicks => self.word_volume(),
            K::AudioInfo => self.word_audio(),
            K::VideoInfo => self.word_video(),
            K::PairEquipment => self.word_pairing(),
            K::NetworkInfo => self.word_network(),
            K::Shortcuts => self.word_shortcuts(),
            K::Switches => self.word_switches(),
            K::Remotes => self.word_ir(),
            _ => return,
        };
        p.text(At(-65, y, 162), &[title], self.label(self.text()).left());
        let value = font(16, self.accent());
        match k {
            K::ScreenTimeout | K::SleepTimeout | K::TimeDisplay => {
                let at = At(79, y, 100);
                if k == K::TimeDisplay {
                    p.text(
                        at,
                        &[if self.elapsed() {
                            "Elapsed"
                        } else {
                            "Remaining"
                        }],
                        value.right(),
                    );
                } else {
                    let n = if k == K::ScreenTimeout {
                        self.screen_secs()
                    } else {
                        self.sleep_secs()
                    };
                    let (q, unit) = if n % 3600 == 0 {
                        (n / 3600, " h")
                    } else if n % 60 == 0 {
                        (n / 60, " min")
                    } else {
                        (n, " s")
                    };
                    p.text(at, &[Decimal::new(q).text(), unit], value.right());
                }
                p.text(
                    At(145, y, 18),
                    &[self.icon_refresh()],
                    font(14, self.secondary()),
                );
            }
            K::VolumeTicks | K::AudioInfo | K::VideoInfo => {
                let enabled = match k {
                    K::VolumeTicks => self.volume_ring(),
                    K::AudioInfo => self.show_audio(),
                    _ => self.show_video(),
                };
                let (x, track, dot) = if enabled {
                    (132, self.accent(), self.on_accent().unwrap_or(0x0d3431))
                } else {
                    (106, self.track().unwrap_or(0x354855), self.secondary())
                };
                p.box_at(Rect(92, y - 14, 54, 28), 14, track, None);
                p.box_at(Rect(x - 10, y - 10, 20, 20), 10, dot, None);
            }
            K::PairEquipment | K::NetworkInfo => {
                p.text(At(140, y, 24), &[self.icon_right()], value)
            }
            _ => p.text(
                At(96, y, 112),
                &[self.word_browse(), "  ", self.icon_right()],
                value.right(),
            ),
        }
    }

    pub(super) fn settings(&self, p: &mut Paint<'_>, only: bool) {
        let (items, count) = self.settings_rows();
        let rows = &items[..count];
        let confirm = self.restore() == CONFIRM;
        let h = self.list_height();
        let bottom = if confirm {
            K::CancelDefaults
        } else if self.observer_settings() {
            K::Home
        } else {
            self.bottom()
        };
        p.0.list_mode(h, !confirm, confirm);
        p.hit(bottom, self.exit().zone());
        if confirm {
            let row = self.confirm_row(rows);
            if let Some(zone) = self.row_zone(row, 0) {
                p.hit(K::ConfirmDefaults, zone);
            }
            if !only {
                self.restore_dialog(p, row);
            }
            return;
        }
        let first = (self.position().max(0) / UNITS) as usize;
        for i in 0..5 {
            let k = rows.get(first + i).copied().unwrap_or_default();
            if k == K::None || (k == K::SaveDisplay && self.display_save() == SAVED) {
                continue;
            }
            if let Some(zone) = self.row_zone(i as i32, self.position() % UNITS * h / UNITS) {
                p.hit(k, zone);
            }
        }
        if only {
            return;
        }
        let back = match bottom {
            K::Home => "Home",
            K::PageBack => "Back",
            _ => "Scenes",
        };
        self.list_frame(p, "Settings", back, true, false);
        self.open_list(p, self.count());
        for (i, &k) in items.iter().enumerate().take(self.count().max(0) as usize) {
            let y = self.row_center(p, i);
            self.setting(p, k, y);
        }
        p.0.put(Draw::Row(0));
    }
}

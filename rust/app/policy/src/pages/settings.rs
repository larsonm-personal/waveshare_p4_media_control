//! Visible rows and confirmation placement come from Face::settings_list.
//! The dial uses the same list for gestures, keyboard actions and scrolling.
use super::*;
use model::{DisplaySave, Restore};

impl Page<'_> {
    fn restore_dialog(&self, p: &mut Paint<'_>, row: i32) {
        self.list_frame(p, "Restore defaults?", "Cancel");
        let geometry = self.face.list_layout().geometry;
        let stock = self.face.reset_stock_files;
        let y = geometry.y + if row == 0 { geometry.height } else { 0 };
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
        p.text(At(0, y - 100, 304), &[a], self.label(self.theme.text));
        p.text(At(0, y - 72, 324), &[b], self.label(self.theme.text));
        p.text(
            At(0, y - 26, 344),
            &[c],
            Font::new(16, self.theme.secondary),
        );
        let y = geometry.center(row);
        p.box_at(
            Rect(-146, y - 24, 292, 48),
            self.corner(14),
            0x392427,
            Some(0x894839),
        );
        p.text(
            At(0, y, 280),
            &[glyphs::REFRESH, "   Restore defaults"],
            self.label(self.theme.warning),
        );
    }

    fn save_button(&self, p: &mut Paint<'_>, y: i32, title: &str) {
        let (fill, edge, icon, ink, caption) = match self.face.display_save {
            DisplaySave::Saved => {
                p.text(
                    At(0, y, 280),
                    &[glyphs::OK, "   Display saved"],
                    self.label(self.theme.accent),
                );
                return;
            }
            DisplaySave::Failed => (
                0x392427,
                0x894839,
                glyphs::REFRESH,
                self.theme.warning,
                "Save failed. Retry",
            ),
            DisplaySave::Ready | DisplaySave::Hidden => (
                self.theme.highlight.unwrap_or(0x102c2d),
                self.theme.border.unwrap_or(0x37716b),
                glyphs::SAVE,
                self.theme.accent,
                title,
            ),
        };
        p.box_at(
            Rect(-146, y - 22, 292, 44),
            self.corner(14),
            fill,
            Some(edge),
        );
        p.text(At(0, y, 278), &[icon, "   ", caption], self.label(ink));
    }

    fn setting_value(&self, p: &mut Paint<'_>, at: At, key: Key, style: Font) {
        let settings = &self.face.settings;
        let delay = match key {
            Key::ScreenTimeout => settings.dark_after,
            Key::SleepTimeout => settings.sleep_after,
            _ => {
                let label = if settings.elapsed {
                    "Elapsed"
                } else {
                    "Remaining"
                };
                p.text(at, &[label], style);
                return;
            }
        };
        let seconds = (delay / 1000) as i32;
        let (value, unit) = if seconds % 3600 == 0 {
            (seconds / 3600, " h")
        } else if seconds % 60 == 0 {
            (seconds / 60, " min")
        } else {
            (seconds, " s")
        };
        p.text(at, &[itoa::Buffer::new().format(value.max(0)), unit], style);
    }

    fn setting(&self, p: &mut Paint<'_>, k: Key, y: i32) {
        let layout = &self.face.pages.layout.settings;
        let title = match k {
            Key::RestoreDefaults => {
                let caption = if self.face.restore == Restore::Failed {
                    "Reset failed. Retry"
                } else {
                    &layout.restore
                };
                p.text(At(0, y, 285), &[caption], self.label(self.theme.warning));
                return;
            }
            Key::SaveDisplay => return self.save_button(p, y, &layout.save),
            Key::ScreenTimeout => &layout.screen,
            Key::SleepTimeout => &layout.sleep,
            Key::TimeDisplay => &layout.playback,
            Key::VolumeTicks => &layout.volume,
            Key::AudioInfo => &layout.audio,
            Key::VideoInfo => &layout.video,
            Key::PairEquipment => &layout.pairing,
            Key::NetworkInfo => &layout.network,
            Key::Shortcuts => &layout.shortcuts,
            Key::Switches => &layout.switches,
            Key::Remotes => &layout.ir,
            _ => return,
        };
        p.text(
            At(-65, y, 162),
            &[title],
            self.label(self.theme.text).left(),
        );
        let value = Font::new(16, self.theme.accent);
        match k {
            Key::ScreenTimeout | Key::SleepTimeout | Key::TimeDisplay => {
                let at = At(79, y, 100);
                self.setting_value(p, at, k, value.right());
                p.text(
                    At(145, y, 18),
                    &[glyphs::REFRESH],
                    Font::new(14, self.theme.secondary),
                );
            }
            Key::VolumeTicks | Key::AudioInfo | Key::VideoInfo => {
                let enabled = match k {
                    Key::VolumeTicks => self.face.settings.volume_ring,
                    Key::AudioInfo => self.face.settings.show_audio,
                    _ => self.face.settings.show_video,
                };
                let (x, track, dot) = if enabled {
                    (
                        132,
                        self.theme.accent,
                        self.theme.on_accent.unwrap_or(0x0d3431),
                    )
                } else {
                    (
                        106,
                        self.theme.track.unwrap_or(0x354855),
                        self.theme.secondary,
                    )
                };
                p.box_at(Rect(92, y - 14, 54, 28), 14, track, None);
                p.box_at(Rect(x - 10, y - 10, 20, 20), 10, dot, None);
            }
            Key::PairEquipment | Key::NetworkInfo => {
                p.text(At(140, y, 24), &[glyphs::RIGHT], value)
            }
            _ => p.text(
                At(96, y, 112),
                &[&layout.browse, "  ", glyphs::RIGHT],
                value.right(),
            ),
        }
    }

    pub(super) fn settings(&self, p: &mut Paint<'_>, only: bool) {
        let items = self.face.settings_list();
        let list = self.face.list;
        let geometry = self.face.list_layout().geometry;
        let confirm = self.face.restore == Restore::Confirm;
        let bottom = if confirm {
            Key::CancelDefaults
        } else if self.face.observer_settings {
            Key::Home
        } else {
            self.face.pages.settings.bottom
        };
        p.0.list_mode(geometry.height, !confirm, confirm);
        p.hit(bottom, geometry.exit.zone());
        if confirm {
            let row = items.confirm_row(list);
            if let Some(zone) = geometry.row_zone(row, 0) {
                p.hit(Key::ConfirmDefaults, zone);
            }
            if !only {
                self.restore_dialog(p, row);
            }
            return;
        }

        let offset = list.pixel_offset(geometry.height);
        for (slot, &key) in items.visible(list).iter().enumerate() {
            if key == Key::SaveDisplay && self.face.display_save == DisplaySave::Saved {
                continue;
            }
            if let Some(zone) = geometry.row_zone(slot as i32, offset) {
                p.hit(key, zone);
            }
        }
        if only {
            return;
        }
        let back = match bottom {
            Key::Home => "Home",
            Key::PageBack => "Back",
            _ => "Scenes",
        };
        self.list_frame(p, "Settings", back);
        self.open_list(p);
        let count = items.rows().len().min(list.count.max(0) as usize);
        for (i, &key) in items.rows()[..count].iter().enumerate() {
            let y = self.row_center(p, i);
            self.setting(p, key, y);
        }
        p.0.put(Draw::Row(0));
    }
}

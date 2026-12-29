use super::*;
use Key as K;

impl Data<'_> {
    pub(super) fn favorites_page(&self, p: &mut Paint<'_>, only: bool) {
        self.ring_targets(p);
        if only {
            return;
        }
        self.ring(p, false);
        p.circle(
            self.center() - 5,
            self.background().unwrap_or(0x0d171f),
            Some(self.border().unwrap_or(0x273944)),
        );
        p.text(
            self.at_heading(),
            &[self.word_title()],
            font(20, self.text()),
        );
        p.text(
            At(0, 0, 220),
            &[self.icon_left(), "   ", self.word_back()],
            font(24, self.accent()),
        );
        p.text(
            self.at_notice(),
            &[self.notice()],
            font(
                16,
                if self.is_warning() {
                    self.warning()
                } else {
                    self.secondary()
                },
            ),
        );
    }

    fn tile(&self, p: &mut Paint<'_>, s: Sector, i: usize) {
        let (icon, color) = match self.scene_icon(i) {
            1 => (self.icon_video(), 0x8fc9ff),
            2 => (self.icon_play(), self.accent()),
            3 => (self.icon_image(), 0xd1b0ff),
            4 => (self.icon_bluetooth(), 0xffc886),
            _ => (self.icon_list(), self.secondary()),
        };
        let selected = self.chosen(i);
        let fill = if selected {
            self.highlight().unwrap_or(0x20373e)
        } else {
            self.button().unwrap_or(0x16212b)
        };
        let edge = s.tile_edge();
        p.arc(edge, edge - s.0 - 4, s.start(), s.end(), fill);
        p.arc(edge, 4, s.start(), s.end(), color);
        let Point { x, y } = s.tile_label();
        p.text(At(x, y - 18, 90), &[icon], font(36, color));
        p.text(
            At(x, y + 28, 130),
            &[self.scene(i)],
            self.caption(self.text()),
        );
        if selected {
            p.text(At(x + 40, y - 18, 32), &[self.icon_ok()], font(16, color));
        }
    }

    fn scene_hub(&self) -> K {
        if self.scene_pending() {
            self.action_cancel()
        } else if self.hub() != K::Off {
            K::None
        } else if self.can_retry_off() {
            self.action_retry()
        } else if self.can_turn_off() {
            K::Off
        } else {
            K::None
        }
    }

    pub(super) fn scenes_page(&self, p: &mut Paint<'_>, only: bool) {
        let bars = [
            (self.top_bar(), self.action_top()),
            (self.bottom_bar(), self.action_bottom()),
        ];
        // Navigation is above the tiles. Reserve even disabled bars and hub.
        for (r, k) in bars {
            p.hit(k, r.zone())
        }
        let hub = self.scene_hub();
        p.hub(hub, self.center());
        for pos in 0..4 {
            let k = self.key(pos);
            let i = (k as usize).wrapping_sub(K::Scene1 as usize);
            if i < 4 && !self.scene(i).is_empty() {
                let s = self.sector(pos);
                p.hit(k, s.zone());
                if !only {
                    self.tile(p, s, i)
                }
            }
        }
        if only {
            return;
        }
        for (r, k) in bars {
            let parts = if k == K::Home {
                [self.icon_home(), "   Home"]
            } else {
                [self.icon_settings(), "   Settings"]
            };
            self.navigation_bar(p, r, &parts);
        }
        p.circle(
            self.center(),
            self.background().unwrap_or(0x0b1117),
            Some(self.border().unwrap_or(0x293743)),
        );
        if matches!(hub, K::CancelScene | K::RetryOff) {
            p.text(At(0, -31, 121), &[self.notice()], self.label(self.text()));
            p.text(At(0, -6, 128), &[self.detail()], font(16, self.warning()));
            p.box_at(
                Rect(-57, 13, 114, 36),
                self.corner(18),
                self.highlight().unwrap_or(0x143c38),
                None,
            );
            let label = if hub == K::CancelScene {
                ["", "Cancel"]
            } else {
                [self.icon_refresh(), "  Retry off"]
            };
            p.text(At(0, 31, 108), &label, font(16, self.accent()));
        } else if hub != K::Off && !self.notice().is_empty() {
            let icon = if self.is_warning() {
                self.icon_warning()
            } else {
                self.icon_refresh()
            };
            p.text(At(0, -30, 80), &[icon], font(22, self.status_ink()));
            p.text(At(0, 3, 132), &[self.notice()], self.label(self.text()));
            p.text(
                At(0, 29, 118),
                &[self.detail()],
                font(16, self.status_ink()),
            );
        } else {
            let (icon, label, ink) = if hub == K::Off {
                (self.icon_power(), "All off", self.warning())
            } else {
                (self.icon_list(), "Scenes", self.accent())
            };
            p.text(At(0, -17, 80), &[icon], font(28, ink));
            p.text(At(0, 21, 120), &[label], self.label(self.text()));
        }
    }
}

//! The readout is shared by the receiver, observer and single-step views.
use super::*;
use Key as K;

impl Data<'_> {
    pub(super) fn status_ink(&self) -> Ink {
        if self.is_warning() {
            self.warning()
        } else {
            self.accent()
        }
    }

    pub(super) fn backdrop(&self, p: &mut Paint<'_>) {
        p.circle(
            227,
            self.background().unwrap_or(0x0d171f),
            Some(self.border().unwrap_or(0x273944)),
        );
    }

    fn readout(&self, p: &mut Paint<'_>) {
        self.draw_level(p, self.center());
        p.text(self.at_audio(), &[self.audio()], font(20, self.text()));
        p.text(
            self.at_detail(),
            &[self.detail()],
            font(16, self.secondary()),
        );
        if !self.notice().is_empty() {
            p.text(
                self.at_notice(),
                &[self.notice()],
                font(16, self.status_ink()),
            );
        } else if self.show_video() && !self.video().is_empty() {
            p.text(self.at_video(), &[self.video()], font(16, self.text()));
        }
        if self.progress() >= 0 {
            self.draw_progress(p);
        } else {
            let At(x, y, w) = self.at_badge();
            if w != 0 {
                p.box_at(
                    Rect(x - w / 2 - 5, y - 17, w + 10, 34),
                    self.corner(17),
                    self.button().unwrap_or(0x1b2a33),
                    None,
                );
                p.text(
                    self.at_badge(),
                    &[self.word_status()],
                    font(14, self.text()),
                );
            }
        }
    }
    pub(super) fn receiver_page(&self, p: &mut Paint<'_>, only: bool) {
        self.ring_targets(p);
        if only {
            return;
        }
        self.ring(
            p,
            self.home_view()
                && self.handsets()
                && self.shortcut() != K::None
                && self.shortcut_area().1 < -100,
        );
        self.readout(p);
    }

    pub(super) fn observer_page(&self, p: &mut Paint<'_>, only: bool) {
        if self.observer_settings() {
            // The upper navigation bar masks the lower one if the layout overlaps.
            p.hit(K::None, self.top_bar().zone());
            p.hit(self.bottom(), self.exit().zone());
        }
        if only {
            return;
        }
        p.arc(212, 65, 0, 360, self.button().unwrap_or(0x101a21));
        let settings = self.observer_settings() && self.bottom() == K::Settings;
        let format = !self.media_format().is_empty();
        let above = settings && self.at_header().2 != 0 && format;
        let mode = [self.icon_eye_open(), "  ", self.word_status()];
        let mode = &mode[..if self.progress() >= 0 { 3 } else { 1 }];
        p.text(
            self.at_observer().shift(if above { -9 } else { 0 }),
            &[self.observer()],
            Font {
                spacing: 2,
                ..font(14, self.secondary())
            },
        );
        if above {
            p.text(
                self.at_header(),
                &[self.media_format()],
                font(16, self.text()),
            );
        }
        if settings {
            self.navigation_bar(p, self.exit(), &[self.icon_settings(), "   Settings"]);
        } else if format && self.at_format().2 != 0 {
            p.text(
                self.at_format(),
                &[self.media_format()],
                font(16, self.text()),
            );
            let At(x, y, w) = self.at_mode();
            p.text(
                At(x, y + 12, (w - 20).max(0)),
                mode,
                font(14, self.accent()),
            );
        } else {
            p.text(
                self.at_mode(),
                mode,
                font(if self.progress() >= 0 { 16 } else { 24 }, self.accent()),
            );
        }
        self.readout(p);
    }

    pub(super) fn playback_page(&self, p: &mut Paint<'_>, only: bool) {
        if only {
            return;
        }
        self.backdrop(p);
        p.arc(214, 10, 132, 48, self.track().unwrap_or(0x283946));
        let percent = self.progress();
        if percent > 0 {
            p.arc(
                214,
                10,
                132,
                (132 + 276 * percent.min(100) / 100) % 360,
                self.accent(),
            );
        }
        p.text(
            self.at_observer(),
            &[self.observer()],
            Font {
                spacing: 2,
                ..font(14, self.secondary())
            },
        );
        p.text(
            self.at_source(),
            &[self.source()],
            font(22, self.status_ink()),
        );
        let style = font(if self.readout_size() == 36 { 36 } else { 48 }, self.text());
        if percent >= 0 {
            p.text(
                self.at_percent(),
                &[Decimal::new(percent).text(), "%"],
                style,
            );
            p.text(self.at_time(), &[self.time()], font(20, self.accent()));
        } else {
            let msg = if self.notice().is_empty() {
                self.word_unavailable()
            } else {
                self.notice()
            };
            p.text(self.at_percent(), &[msg], style);
        }
        p.text(self.at_detail(), &[self.detail()], font(20, self.text()));
        p.text(self.at_audio(), &[self.audio()], font(16, self.secondary()));
        p.text(self.at_video(), &[self.video()], font(16, self.secondary()));
        p.text(
            self.at_badge(),
            &[self.icon_eye_open(), "  ", self.word_status()],
            font(16, self.secondary()),
        );
    }

    pub(super) fn step_page(&self, p: &mut Paint<'_>, only: bool) {
        let armed = self.can_volume();
        let top = match self.step_action() {
            K::ArmStep => self.action_arm(),
            K::CancelStep => self.action_cancel(),
            _ => K::None,
        };
        let a = self.sector(0);
        let b = self.sector(2);
        p.hub(K::None, self.center());
        if top != K::None {
            p.hit(top, a.zone())
        }
        if armed && self.action_bottom() != K::None {
            p.hit(self.action_bottom(), b.zone())
        }
        if only {
            return;
        }
        p.arc(
            b.edge(),
            b.thickness(),
            b.start(),
            b.end(),
            if armed {
                0x462624
            } else {
                self.button().unwrap_or(0x121e28)
            },
        );
        let Point { x, y } = a.label();
        if top == K::None {
            p.text(
                At(x, y, 208),
                &["ONE STEP"],
                Font {
                    spacing: 2,
                    ..font(16, self.secondary())
                },
            );
        } else {
            p.arc(a.edge(), a.thickness(), a.start(), a.end(), 0x163739);
            p.text(
                At(x, y, 200),
                &[if armed { "Cancel" } else { "Arm one step" }],
                font(20, self.accent()),
            );
        }
        self.draw_level(p, self.center());
        p.text(
            self.at_audio(),
            &[self.audio()],
            font(
                22,
                if armed {
                    self.warning()
                } else {
                    self.status_ink()
                },
            ),
        );
        p.text(self.at_detail(), &[self.detail()], self.label(self.text()));
        p.text(
            self.at_zone(),
            &[self.word_status()],
            font(16, self.secondary()),
        );
        let Point { x, y } = b.label();
        let at = At(x, y, 178);
        if armed {
            p.text(at, &[self.icon_minus(), "  0.5 dB"], font(20, self.text()));
        } else {
            p.text(at, &["Locked"], font(20, self.secondary()));
        }
    }
}

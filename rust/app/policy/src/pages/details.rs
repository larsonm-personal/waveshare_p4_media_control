//! The readout is shared by the receiver, observer and single-step views.
use super::*;

impl Page<'_> {
    pub(super) fn status_ink(&self) -> Ink {
        if self.face.warning {
            self.theme.warning
        } else {
            self.theme.accent
        }
    }

    pub(super) fn backdrop(&self, p: &mut Paint<'_>) {
        p.circle(
            227,
            self.theme.background.unwrap_or(0x0d171f),
            Some(self.theme.border.unwrap_or(0x273944)),
        );
    }

    fn readout(&self, p: &mut Paint<'_>, center: i32, layout: &model::ReadoutLayout) {
        self.draw_level(p, center, layout.source, layout.volume, &layout.muted);
        p.text(
            layout.audio,
            &[&self.face.audio],
            Font::new(20, self.theme.text),
        );
        p.text(
            layout.detail,
            &[&self.face.detail],
            Font::new(16, self.theme.secondary),
        );
        if !self.face.notice.is_empty() {
            p.text(
                layout.notice,
                &[&self.face.notice],
                Font::new(16, self.status_ink()),
            );
        } else if self.face.settings.show_video && !self.face.video.is_empty() {
            p.text(
                layout.video,
                &[&self.face.video],
                Font::new(16, self.theme.text),
            );
        }
        if self.face.progress >= 0 {
            self.draw_progress(p, layout.progress, layout.percent, layout.time);
        } else {
            let At(x, y, w) = layout.badge;
            if w != 0 {
                p.box_at(
                    Rect(x - w / 2 - 5, y - 17, w + 10, 34),
                    self.corner(17),
                    self.theme.button.unwrap_or(0x1b2a33),
                    None,
                );
                p.text(
                    layout.badge,
                    &[&layout.status],
                    Font::new(14, self.theme.text),
                );
            }
        }
    }
    pub(super) fn receiver_page(&self, p: &mut Paint<'_>, only: bool) {
        let ring = &self.face.pages.receiver;
        self.ring_targets(p, ring, Key::None);
        if only {
            return;
        }
        self.ring(
            p,
            ring,
            self.face.view == View::Home
                && self.face.has_handsets()
                && self.face.pages.full_remote != Key::None
                && self.face.pages.remote_button.1 < -100,
        );
        self.readout(p, ring.regions.center, &self.face.pages.layout.receiver);
    }

    pub(super) fn observer_page(&self, p: &mut Paint<'_>, only: bool) {
        let layout = &self.face.pages.layout.observer;
        let actions = &self.face.pages.observer;
        if self.face.observer_settings {
            // The upper navigation bar masks the lower one if the layout overlaps.
            p.hit(Key::None, model::TOP_BAR.zone());
            p.hit(actions.bottom, actions.bar.zone());
        }
        if only {
            return;
        }
        p.arc(212, 65, 0, 360, self.theme.button.unwrap_or(0x101a21));
        let settings = self.face.observer_settings && actions.bottom == Key::Settings;
        let format = !self.face.media_format.is_empty();
        let above = settings && layout.header.2 != 0 && format;
        let mode = [glyphs::EYE_OPEN, "  ", &layout.readout.status];
        let mode = &mode[..if self.face.progress >= 0 { 3 } else { 1 }];
        p.text(
            layout.observer.shift(if above { -9 } else { 0 }),
            &[&self.face.observer],
            Font {
                spacing: 2,
                ..Font::new(14, self.theme.secondary)
            },
        );
        if above {
            p.text(
                layout.header,
                &[&self.face.media_format],
                Font::new(16, self.theme.text),
            );
        }
        if settings {
            self.navigation_bar(p, actions.bar, &[glyphs::SETTINGS, "   Settings"]);
        } else if format && layout.format.2 != 0 {
            p.text(
                layout.format,
                &[&self.face.media_format],
                Font::new(16, self.theme.text),
            );
            let At(x, y, w) = layout.mode;
            p.text(
                At(x, y + 12, (w - 20).max(0)),
                mode,
                Font::new(14, self.theme.accent),
            );
        } else {
            p.text(
                layout.mode,
                mode,
                Font::new(
                    if self.face.progress >= 0 { 16 } else { 24 },
                    self.theme.accent,
                ),
            );
        }
        self.readout(p, model::HUB, &layout.readout);
    }

    pub(super) fn playback_page(&self, p: &mut Paint<'_>, only: bool) {
        if only {
            return;
        }
        let layout = &self.face.pages.layout.playback;
        self.backdrop(p);
        p.arc(214, 10, 132, 48, self.theme.track.unwrap_or(0x283946));
        let percent = self.face.progress;
        if percent > 0 {
            p.arc(
                214,
                10,
                132,
                (132 + 276 * percent.min(100) / 100) % 360,
                self.theme.accent,
            );
        }
        p.text(
            layout.observer,
            &[&self.face.observer],
            Font {
                spacing: 2,
                ..Font::new(14, self.theme.secondary)
            },
        );
        p.text(
            layout.source,
            &[&self.face.source],
            Font::new(22, self.status_ink()),
        );
        let style = Font::new(
            if self.theme.readout_size == 36 {
                36
            } else {
                48
            },
            self.theme.text,
        );
        if percent >= 0 {
            p.text(
                layout.percent,
                &[itoa::Buffer::new().format(percent.max(0)), "%"],
                style,
            );
            p.text(
                layout.time,
                &[&self.face.time],
                Font::new(20, self.theme.accent),
            );
        } else {
            let msg = if self.face.notice.is_empty() {
                layout.unavailable.as_str()
            } else {
                self.face.notice.as_str()
            };
            p.text(layout.percent, &[msg], style);
        }
        p.text(
            layout.detail,
            &[&self.face.detail],
            Font::new(20, self.theme.text),
        );
        p.text(
            layout.audio,
            &[&self.face.audio],
            Font::new(16, self.theme.secondary),
        );
        p.text(
            layout.video,
            &[&self.face.video],
            Font::new(16, self.theme.secondary),
        );
        p.text(
            layout.badge,
            &[glyphs::EYE_OPEN, "  ", &layout.status],
            Font::new(16, self.theme.secondary),
        );
    }

    pub(super) fn step_page(&self, p: &mut Paint<'_>, only: bool) {
        let layout = &self.face.pages.layout.step;
        let actions = &self.face.pages.step;
        let armed = self.face.controls.volume;
        let top = match self.face.step_action {
            Key::ArmStep => actions.arm,
            Key::CancelStep => actions.cancel,
            _ => Key::None,
        };
        let a = actions.regions.sectors[0];
        let b = actions.regions.sectors[2];
        p.hub(Key::None, actions.regions.center);
        if top != Key::None {
            p.hit(top, a.zone())
        }
        if armed && actions.bottom != Key::None {
            p.hit(actions.bottom, b.zone())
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
                self.theme.button.unwrap_or(0x121e28)
            },
        );
        let Point { x, y } = a.label();
        if top == Key::None {
            p.text(
                At(x, y, 208),
                &["ONE STEP"],
                Font {
                    spacing: 2,
                    ..Font::new(16, self.theme.secondary)
                },
            );
        } else {
            p.arc(a.edge(), a.thickness(), a.start(), a.end(), 0x163739);
            p.text(
                At(x, y, 200),
                &[if armed { "Cancel" } else { "Arm one step" }],
                Font::new(20, self.theme.accent),
            );
        }
        self.draw_level(
            p,
            actions.regions.center,
            layout.source,
            layout.volume,
            &layout.muted,
        );
        p.text(
            layout.audio,
            &[&self.face.audio],
            Font::new(
                22,
                if armed {
                    self.theme.warning
                } else {
                    self.status_ink()
                },
            ),
        );
        p.text(
            layout.detail,
            &[&self.face.detail],
            self.label(self.theme.text),
        );
        p.text(
            layout.zone,
            &[&layout.status],
            Font::new(16, self.theme.secondary),
        );
        let Point { x, y } = b.label();
        let at = At(x, y, 178);
        if armed {
            p.text(
                at,
                &[glyphs::MINUS, "  0.5 dB"],
                Font::new(20, self.theme.text),
            );
        } else {
            p.text(at, &["Locked"], Font::new(20, self.theme.secondary));
        }
    }
}

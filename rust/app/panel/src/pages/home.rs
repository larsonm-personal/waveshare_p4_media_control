use super::*;

impl Page<'_> {
    pub(super) fn draw_level(
        &self,
        p: &mut Paint<'_>,
        center: i32,
        source: At,
        volume: At,
        muted: &str,
    ) {
        p.circle(
            center,
            self.theme.background.unwrap_or(0x090f14),
            Some(self.theme.border.unwrap_or(0x23333e)),
        );
        if self.face.settings.volume_ring {
            let ticks = self.face.level.clamp(0, 100) * 60 / 100;
            let active = if self.face.muted {
                self.theme.warning
            } else {
                self.theme.accent
            };
            for i in 0..60 {
                let angle = (122 + 5 * i) % 360;
                let color = if i < ticks {
                    active
                } else {
                    self.theme.track.unwrap_or(0x30414a)
                };
                p.arc(
                    227,
                    if i % 5 == 0 { 11 } else { 8 },
                    angle,
                    (angle + 3) % 360,
                    color,
                );
            }
        }
        p.text(
            source,
            &[&self.face.source],
            Font {
                spacing: 1,
                ..self.label(self.theme.accent)
            },
        );
        let At(x, y, w) = volume;
        if w == 0 {
            return;
        }
        if self.face.muted {
            p.text(
                At(x, y, w + 50),
                &[muted],
                Font::new(36, self.theme.warning),
            );
        } else {
            let off = if self.face.units.is_empty() { 0 } else { 16 };
            let size = if self.theme.readout_size == 36 {
                36
            } else {
                48
            };
            p.text(
                At(x - off, y, w),
                &[&self.face.volume],
                Font::new(size, self.theme.text),
            );
            p.after_label(
                At(x + 10, y + 8, 50),
                &[&self.face.units],
                self.label(self.theme.secondary),
            );
        }
    }

    pub(super) fn draw_progress(&self, p: &mut Paint<'_>, bar: At, percent: At, time: At) {
        let Some(progress) = &self.face.progress else {
            return;
        };
        let n = i32::from(progress.percent);
        let At(x, y, w) = bar;
        if w > 0 {
            let h = self.theme.progress_height;
            let bar = Rect(x - w / 2, y - h / 2, w, h);
            p.box_at(bar, h / 2, self.theme.track.unwrap_or(0x30414a), None);
            if n > 0 {
                p.box_at(
                    Rect(bar.0, bar.1, (w * n.min(100) / 100).max(2), h),
                    h / 2,
                    self.theme.accent,
                    None,
                );
            }
        }
        let style = Font::new(16, self.theme.accent);
        p.text(percent, &[itoa::Buffer::new().format(n), "%"], style.left());
        p.text(
            time,
            &[&progress.label],
            Font::new(16, self.theme.text).right(),
        );
    }

    pub(super) fn home(&self, p: &mut Paint<'_>, only: bool) {
        let ring = &self.face.pages.home;
        let layout = &self.face.pages.layout.home;
        let center = if self.face.remote == model::RemoteState::Ready {
            Key::UseRemote
        } else {
            self.face.enabled_key(ring.center)
        };
        let shortcut = self.face.has_handsets() && self.face.pages.full_remote != Key::None;
        let button = self.face.pages.remote_button;
        if shortcut {
            p.hit(self.face.pages.full_remote, button.zone());
        }
        self.ring(p, ring, center, only, shortcut && button.1 < -100);
        if only {
            return;
        }
        self.draw_level(
            p,
            ring.regions.center,
            layout.source,
            layout.volume,
            &layout.muted,
        );
        let transport = center != Key::None;
        let preset = !self.face.preset.is_empty() && self.face.preset != self.face.source;
        let compact = transport && (!self.face.notice.is_empty() || preset);
        if center == Key::UseRemote {
            p.box_at(
                Rect(-94, -21, 188, 42),
                self.corner(21),
                self.theme.highlight.unwrap_or(0x143c38),
                None,
            );
            p.text(
                At(0, 0, 176),
                &["Control Phone"],
                Font::new(16, self.theme.accent),
            );
        } else if transport {
            self.home_transport(p, center, compact);
        }
        self.home_formats(p, transport, compact);
        let notice = layout.notice.shift(if compact { 7 } else { 0 });
        if !self.face.notice.is_empty() {
            p.text(
                notice,
                &[&self.face.notice],
                Font::new(16, self.status_ink()),
            );
        } else if preset {
            p.text(
                notice,
                &[glyphs::LIST, "  ", &self.face.preset],
                Font::new(16, self.theme.accent),
            );
        }
        self.draw_progress(p, layout.progress, layout.percent, layout.time);
        if shortcut {
            self.handset_shortcut(p, button);
        }
    }

    fn home_transport(&self, p: &mut Paint<'_>, key: Key, compact: bool) {
        let layout = &self.face.pages.layout.home;
        let y = if compact { -11 } else { -2 };
        p.box_at(
            Rect(-65, y - 19, 130, 38),
            self.corner(19),
            self.theme.highlight.unwrap_or(0x143c38),
            None,
        );
        let at = At(0, y, 122);
        let color = self.theme.accent;
        match self.playback_label(key) {
            Key::Play => p.text(
                at,
                &[layout.play.as_str(), " / ", &layout.pause],
                Font::new(16, color),
            ),
            Key::PauseOnly => p.text(
                at,
                &[glyphs::PAUSE, "   ", &layout.pause],
                self.label(color),
            ),
            _ => p.text(at, &[glyphs::PLAY, "   ", &layout.play], self.label(color)),
        }
    }

    fn home_formats(&self, p: &mut Paint<'_>, transport: bool, compact: bool) {
        let layout = &self.face.pages.layout.home;
        let shift = if !transport {
            -39
        } else if compact {
            -15
        } else {
            0
        };
        let audio = layout.audio.2 != 0
            && (!self.face.controls.playback
                || (self.face.settings.show_audio && !self.face.audio.is_empty()));
        let second = layout.video.2 != 0
            && (!self.face.detail.is_empty()
                || (self.face.settings.show_video && !self.face.video.is_empty()));
        let first = shift
            + if transport && !(audio && second) {
                10
            } else {
                0
            };
        if audio {
            p.text(
                layout.audio.shift(first),
                &[&self.face.audio],
                self.label(self.theme.text),
            );
        }
        if second {
            let y = if audio { shift } else { first - 23 };
            let text = if self.face.detail.is_empty() {
                self.face.video.as_str()
            } else {
                self.face.detail.as_str()
            };
            p.text(
                layout.video.shift(y),
                &[text],
                Font::new(16, self.theme.secondary),
            );
        }
    }

    fn handset_shortcut(&self, p: &mut Paint<'_>, button: Rect) {
        let Rect(x, y, w, _) = button;
        p.box_at(
            button.bounds(),
            self.corner(18),
            self.theme.highlight.unwrap_or(0x143c38),
            Some(self.theme.accent),
        );
        let caption = match self.face.pages.full_remote.handset_slot() {
            None => "Full",
            Some(slot) if self.face.handsets[slot] => {
                self.face.pages.layout.handsets.roles[slot].label.as_str()
            }
            Some(_) => self.face.pages.layout.handsets.missing.as_str(),
        };
        p.text(
            At(x, y - 10, w),
            &[caption],
            Font::new(16, self.theme.accent),
        );
        p.text(
            At(x, y + 10, w),
            &["remote"],
            Font::new(16, self.theme.text),
        );
    }
}

use super::*;
use Key as K;

fn index(key: Key, first: Key) -> usize {
    (key as u32).saturating_sub(first as u32) as usize
}

/// A keyboard action asks the same question as a visible sector. A caller
/// can answer from fixed masks without sending a page or allocating a frame.
pub trait HomeKeys {
    fn assigned(&self, i: usize) -> bool;
    fn has_ir(&self, i: usize) -> bool;
    fn has_scene(&self, i: usize) -> bool;
    fn blocked(&self, i: usize) -> bool;
    fn allows(&self, i: usize) -> bool;
    fn can_navigation(&self) -> bool;
    fn can_playback(&self) -> bool;
    fn can_volume(&self) -> bool;
    fn handsets(&self) -> bool {
        (0..4).any(|i| self.assigned(i))
    }

    fn enabled(&self, key: Key) -> Key {
        use K::*;
        let yes = match key {
            ReceiverHandset | TvHandset | DiscHandset | ShieldHandset => {
                self.assigned(index(key, ReceiverHandset))
            }
            FullRemote => self.handsets(),
            Mute | Quieter | Louder => self.can_volume(),
            ScreenOff | Home | Favorites | PageBack | Scenes | Settings => true,
            NavHome | NavBack | PlayerKeypad => {
                self.can_navigation() && (key == PlayerKeypad || self.allows(index(key, NavUp)))
            }
            IrTop | IrRight | IrBottom | IrLeft => self.has_ir(index(key, IrTop)),
            EquipmentTop | EquipmentRight | EquipmentBottom | EquipmentLeft => {
                !self.blocked(index(key, EquipmentTop))
            }
            Scene1 | Scene2 | Scene3 | Scene4 => self.has_scene(index(key, Scene1)),
            PlayOnly | PauseOnly | Play | Previous | Next => {
                self.can_playback() && self.allows(index(key, NavUp))
            }
            _ => false,
        };
        if yes { key } else { None }
    }
}
impl HomeKeys for Data<'_> {
    fn assigned(&self, i: usize) -> bool {
        self.assigned(i)
    }
    fn has_ir(&self, i: usize) -> bool {
        !self.name(i).is_empty()
    }
    fn has_scene(&self, i: usize) -> bool {
        !self.scene(i).is_empty()
    }
    fn blocked(&self, i: usize) -> bool {
        self.blocked(i)
    }
    fn allows(&self, i: usize) -> bool {
        self.allows(i)
    }
    fn can_navigation(&self) -> bool {
        self.can_navigation()
    }
    fn can_playback(&self) -> bool {
        self.can_playback()
    }
    fn can_volume(&self) -> bool {
        self.can_volume()
    }
}

impl Data<'_> {
    fn playback_label(&self, key: Key) -> Key {
        if key != K::Play || !self.playback_known() {
            key
        } else if self.playing() {
            K::PauseOnly
        } else {
            K::PlayOnly
        }
    }

    pub(super) fn ring_targets(&self, p: &mut Paint<'_>) {
        let hub = match self.kind {
            Kind::Receiver => K::None,
            Kind::Favorites => self.hub(),
            _ => self.enabled(self.hub()),
        };
        p.hub(hub, self.center());
        for i in 0..4 {
            let key = self.enabled(self.key(i));
            if key != K::None {
                p.hit(key, self.sector(i).zone());
            }
        }
    }

    pub(super) fn ring(&self, p: &mut Paint<'_>, alongside: bool) {
        for i in 0..4 {
            let k = self.key(i);
            if k == K::None {
                continue;
            }
            let active = if self.kind == Kind::Remote {
                if self.can_playback() { k } else { K::None }
            } else {
                self.enabled(k)
            };
            let enabled = active != K::None;
            let bg = if k == K::Mute && self.is_muted() {
                0x462624
            } else if active == K::Scenes {
                self.highlight().unwrap_or(0x133332)
            } else {
                self.button().unwrap_or(0x18232d)
            };
            let region = self.sector(i);
            p.arc(
                region.edge(),
                region.thickness(),
                region.start(),
                region.end(),
                bg,
            );
            let Point { x, y } = region.label();
            let ink = if enabled { self.text() } else { 0x586b79 };
            let offset = if alongside && x == 0 && y < 0 {
                if self.shortcut_area().0 > 0 { -46 } else { 46 }
            } else {
                0
            };
            let accent = self.accent();
            let mut label =
                |dy, w, parts: &[&str], px, color| p.text(At(x, y + dy, w), parts, font(px, color));
            match k {
                K::Mute => {
                    let (icon, ink) = if self.is_muted() {
                        (self.icon_mute(), self.warning())
                    } else {
                        (self.icon_volume_max(), ink)
                    };
                    p.text(At(x + offset, y, 100), &[icon], font(32, ink));
                }
                K::Favorites if x == 0 => {
                    p.text(At(x + offset, y, 118), &["Favorites"], font(20, accent))
                }
                K::Favorites => label(0, 76, &["Favorites"], 14, accent),
                K::Scenes if x == 0 => label(0, 160, &[self.icon_list(), "  Scenes"], 20, accent),
                K::Scenes => {
                    label(-12, 68, &[self.icon_list()], 22, accent);
                    label(14, 68, &["Scenes"], 14, accent);
                }
                K::NavHome | K::NavBack => {
                    label(-11, 68, &["Player"], 14, ink);
                    label(
                        11,
                        68,
                        &[if k == K::NavHome { "Home" } else { "Back" }],
                        14,
                        ink,
                    );
                }
                K::PlayerKeypad if x == 0 => label(0, 164, &["Player keypad"], 20, ink),
                K::PlayerKeypad => {
                    label(-11, 68, &["Player"], 14, ink);
                    label(11, 68, &["keypad"], 14, ink);
                }
                K::Settings => label(0, 68, &[self.icon_settings()], 28, ink),
                K::PlayOnly | K::PauseOnly | K::Play => match self.playback_label(k) {
                    K::Play => label(0, 68, &[self.icon_play(), " ", self.icon_pause()], 28, ink),
                    K::PauseOnly => label(0, 68, &[self.icon_pause()], 28, ink),
                    _ => label(0, 68, &[self.icon_play()], 28, ink),
                },
                K::Scene1 | K::Scene2 | K::Scene3 | K::Scene4 if enabled => {
                    label(-12, 68, &[self.icon_list()], 20, accent);
                    label(
                        14,
                        if x == 0 { 164 } else { 68 },
                        &[self.scene(index(k, K::Scene1))],
                        14,
                        self.text(),
                    );
                }
                K::EquipmentTop | K::EquipmentRight | K::EquipmentBottom | K::EquipmentLeft => {
                    let slot = index(k, K::EquipmentTop);
                    if self.blocked(slot) {
                        label(-11, 82, &[self.reason(slot)], 14, ink);
                    } else {
                        label(-11, 68, &[self.icon_settings()], 16, ink);
                    }
                    label(
                        12,
                        if x == 0 { 164 } else { 68 },
                        &[self.name(slot)],
                        14,
                        ink,
                    );
                }
                K::IrTop | K::IrRight | K::IrBottom | K::IrLeft if enabled => {
                    label(-12, 68, &["IR"], 16, accent);
                    label(
                        12,
                        if x == 0 { 164 } else { 68 },
                        &[self.name(index(k, K::IrTop))],
                        14,
                        self.text(),
                    );
                }
                K::Previous => label(0, 68, &[self.icon_prev()], 28, ink),
                K::Next => label(0, 68, &[self.icon_next()], 28, ink),
                K::ScreenOff if x == 0 => label(0, 172, &["Screen off"], 20, accent),
                K::ScreenOff => {
                    label(-11, 76, &["Screen"], 16, accent);
                    label(11, 76, &["off"], 16, accent);
                }
                K::Quieter => label(0, 68, &[self.icon_minus()], 28, ink),
                K::Louder => label(0, 68, &[self.icon_plus()], 28, ink),
                _ => (),
            }
        }
    }

    pub(super) fn draw_level(&self, p: &mut Paint<'_>, center: i32) {
        p.circle(
            center,
            self.background().unwrap_or(0x090f14),
            Some(self.border().unwrap_or(0x23333e)),
        );
        if self.volume_ring() {
            let ticks = self.level().clamp(0, 100) * 60 / 100;
            let active = if self.is_muted() {
                self.warning()
            } else {
                self.accent()
            };
            for i in 0..60 {
                let angle = (122 + 5 * i) % 360;
                let color = if i < ticks {
                    active
                } else {
                    self.track().unwrap_or(0x30414a)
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
            self.at_source(),
            &[self.source()],
            Font {
                spacing: 1,
                ..self.label(self.accent())
            },
        );
        let At(x, y, w) = self.at_volume();
        if w == 0 {
            return;
        }
        if self.is_muted() {
            p.text(
                At(x, y, w + 50),
                &[self.word_muted()],
                font(36, self.warning()),
            );
        } else {
            let off = if self.units().is_empty() { 0 } else { 16 };
            let size = if self.readout_size() == 36 { 36 } else { 48 };
            p.text(At(x - off, y, w), &[self.volume()], font(size, self.text()));
            p.text(
                At(x + 10, y + 8, 50),
                &[self.units()],
                Font {
                    follows: true,
                    ..self.label(self.secondary())
                },
            );
        }
    }

    pub(super) fn draw_progress(&self, p: &mut Paint<'_>) {
        let n = self.progress();
        if n < 0 {
            return;
        }
        let At(x, y, w) = self.at_progress();
        if w > 0 {
            let h = self.progress_height();
            let bar = Rect(x - w / 2, y - h / 2, w, h);
            p.box_at(bar, h / 2, self.track().unwrap_or(0x30414a), None);
            if n > 0 {
                p.box_at(
                    Rect(bar.0, bar.1, (w * n.min(100) / 100).max(2), h),
                    h / 2,
                    self.accent(),
                    None,
                );
            }
        }
        let style = font(16, self.accent());
        p.text(
            self.at_percent(),
            &[Decimal::new(n).text(), "%"],
            style.left(),
        );
        p.text(
            self.at_time(),
            &[self.time()],
            font(16, self.text()).right(),
        );
    }

    pub(super) fn home(&self, p: &mut Paint<'_>, only: bool) {
        let shortcut = self.handsets() && self.shortcut() != K::None;
        let button = self.shortcut_area();
        if shortcut {
            p.hit(self.shortcut(), button.zone());
        }
        self.ring_targets(p);
        if only {
            return;
        }
        self.ring(p, shortcut && button.1 < -100);
        self.draw_level(p, self.center());
        let center = self.enabled(self.hub());
        let transport = center != K::None;
        let preset = !self.preset().is_empty() && self.preset() != self.source();
        let compact = transport && (!self.notice().is_empty() || preset);
        if transport {
            let y = if compact { -11 } else { -2 };
            p.box_at(
                Rect(-65, y - 19, 130, 38),
                self.corner(19),
                self.highlight().unwrap_or(0x143c38),
                None,
            );
            let at = At(0, y, 122);
            let color = self.accent();
            match self.playback_label(center) {
                K::Play => p.text(
                    at,
                    &[self.word_play(), " / ", self.word_pause()],
                    font(16, color),
                ),
                K::PauseOnly => p.text(
                    at,
                    &[self.icon_pause(), "   ", self.word_pause()],
                    self.label(color),
                ),
                _ => p.text(
                    at,
                    &[self.icon_play(), "   ", self.word_play()],
                    self.label(color),
                ),
            }
        }
        let shift = if !transport {
            -39
        } else if compact {
            -15
        } else {
            0
        };
        let audio = self.at_audio().2 != 0
            && (!self.can_playback() || (self.show_audio() && !self.audio().is_empty()));
        let second = self.at_video().2 != 0
            && (!self.detail().is_empty() || (self.show_video() && !self.video().is_empty()));
        let first = shift
            + if transport && !(audio && second) {
                10
            } else {
                0
            };
        if audio {
            p.text(
                self.at_audio().shift(first),
                &[self.audio()],
                self.label(self.text()),
            );
        }
        if second {
            let y = if audio { shift } else { first - 23 };
            let text = if self.detail().is_empty() {
                self.video()
            } else {
                self.detail()
            };
            p.text(
                self.at_video().shift(y),
                &[text],
                font(16, self.secondary()),
            );
        }
        let notice = self.at_notice().shift(if compact { 7 } else { 0 });
        if !self.notice().is_empty() {
            p.text(
                notice,
                &[self.notice()],
                font(
                    16,
                    if self.is_warning() {
                        self.warning()
                    } else {
                        self.accent()
                    },
                ),
            );
        } else if preset {
            p.text(
                notice,
                &[self.icon_list(), "  ", self.preset()],
                font(16, self.accent()),
            );
        }
        self.draw_progress(p);
        if shortcut {
            let Rect(x, y, w, _) = button;
            p.box_at(
                button.bounds(),
                self.corner(18),
                self.highlight().unwrap_or(0x143c38),
                Some(self.accent()),
            );
            let slot = (self.shortcut() as usize).wrapping_sub(K::ReceiverHandset as usize);
            let caption = if slot >= 4 {
                "Full"
            } else if self.assigned(slot) {
                self.role(slot)
            } else {
                self.missing()
            };
            p.text(At(x, y - 10, w), &[caption], font(16, self.accent()));
            p.text(At(x, y + 10, w), &["remote"], font(16, self.text()));
        }
    }
}

//! The direct remote and player keypad share actions and labels. A blocked
//! circle still claims its footprint before either navigation rectangle.
use super::*;
use Key as K;
const SAVED: i32 = 1;
const READY: i32 = 2;
const ACTIVE: i32 = 3;

impl Data<'_> {
    fn remote_caption(&self, p: &mut Paint<'_>, s: Sector, parts: &[&str]) {
        p.arc(
            s.edge(),
            s.thickness(),
            s.start(),
            s.end(),
            self.highlight().unwrap_or(0x102c2d),
        );
        let Point { x, y } = s.label();
        p.text(At(x, y, 182), parts, self.label(self.accent()));
    }

    fn transport_label(&self, p: &mut Paint<'_>, at: At, style: Font, key: K) {
        match key {
            K::PlayOnly => p.text(at, &[self.icon_play(), "   Play"], style),
            K::PauseOnly => p.text(at, &[self.icon_pause(), "   Pause"], style),
            _ => p.text(
                at,
                &[self.icon_play(), " ", self.icon_pause(), "   Play / Pause"],
                style,
            ),
        }
    }

    fn transport_ink(&self, lit: bool) -> Ink {
        if lit {
            self.on_accent().unwrap_or(0x0a211e)
        } else {
            self.accent()
        }
    }
    fn transport_fill(&self, lit: bool) -> Ink {
        if lit {
            self.accent()
        } else {
            self.highlight().unwrap_or(0x16423c)
        }
    }

    pub(super) fn remote_page(&self, p: &mut Paint<'_>, only: bool) {
        let active = self.remote_state() == ACTIVE;
        let media = active && self.can_playback();
        let top = if self.can_navigation() {
            self.action_top()
        } else {
            K::None
        };
        let bottom = if active {
            self.action_exit()
        } else {
            self.action_bottom()
        };
        let hub = match self.remote_state() {
            0 => self.action_unpaired(),
            SAVED => self.action_saved(),
            READY => self.action_ready(),
            ACTIVE if media => self.action_active(),
            _ => K::None,
        };
        p.hub(hub, self.center());
        for i in 0..4 {
            let k = match i {
                0 => top,
                2 => bottom,
                _ if media => self.key(i),
                _ => K::None,
            };
            if k != K::None {
                p.hit(k, self.sector(i).zone());
            }
        }
        if only {
            return;
        }
        self.backdrop(p);
        if top == K::ControlShield {
            self.remote_caption(p, self.sector(0), &["Control Shield"]);
        } else if !self.can_navigation() {
            let Point { x, y } = self.sector(0).label();
            p.text(
                At(x, y, 228),
                &[self.icon_wifi(), "   No receiver"],
                font(16, self.warning()),
            );
        }
        if active {
            self.ring(p, false);
        }
        let edge = if active {
            self.accent()
        } else {
            self.border().unwrap_or(0x314755)
        };
        p.circle(
            self.center(),
            self.background().unwrap_or(0x0a1118),
            Some(edge),
        );
        p.text(
            self.at_heading(),
            &[self.icon_bluetooth(), "  ", self.word_title()],
            font(16, self.accent()),
        );
        p.text(self.at_source(), &[self.source()], font(32, self.text()));
        if !active || self.action_active() != K::None {
            let (fill, ink) = if hub == K::None {
                (self.button().unwrap_or(0x182d36), self.secondary())
            } else {
                (self.transport_fill(active), self.transport_ink(active))
            };
            p.box_at(Rect(-108, -2, 216, 46), self.corner(23), fill, None);
            let style = self.label(ink);
            let at = At(0, 21, 202);
            match self.remote_state() {
                ACTIVE => self.transport_label(p, at, style, K::Play),
                READY => p.text(at, &["Control ", self.source()], style),
                SAVED => p.text(at, &["Connect ", self.source()], style),
                _ => p.text(at, &["Pair a device"], style),
            }
        }
        let (msg, ink) = if self.notice().is_empty() {
            (self.detail(), self.secondary())
        } else {
            (self.notice(), self.accent())
        };
        p.text(self.at_notice(), &[msg], font(14, ink));
        let label = if active {
            [self.icon_left(), "   Exit remote"]
        } else {
            [self.icon_settings(), "   Devices"]
        };
        self.remote_caption(p, self.sector(2), &label);
    }

    fn pad_key(&self, k: K) -> K {
        match (self.standalone(), k) {
            (true, K::NavBack) => K::Back,
            (true, K::NavHome) => K::Home,
            _ => k,
        }
    }
    fn pad_enabled(&self, k: K) -> bool {
        let slot = (k as usize).wrapping_sub(K::NavUp as usize);
        let allowed = slot >= 12 || self.allows(slot);
        allowed
            && if matches!(k, K::Previous | K::Next) {
                self.can_playback()
            } else {
                self.can_navigation()
            }
    }

    fn pad_button(&self, p: &mut Paint<'_>, c: Circle, k: K, enabled: bool) {
        let Circle(x, y, r) = c;
        let selected = enabled && self.lit_key() == k;
        let lit = selected || (enabled && k == K::Select);
        let (fill, ink) = if !enabled {
            (0x162029, 0x5c7180)
        } else if lit {
            (self.accent(), self.transport_ink(true))
        } else {
            (
                self.button()
                    .unwrap_or(if x != 0 && y != 0 { 0x192733 } else { 0x1d3941 }),
                self.text(),
            )
        };
        p.box_at(
            Rect(x - r, y - r, 2 * r, 2 * r),
            r,
            fill,
            selected.then_some(self.text()),
        );
        let label = match k {
            K::NavUp => self.icon_up(),
            K::NavDown => self.icon_down(),
            K::NavLeft => self.icon_left(),
            K::NavRight => self.icon_right(),
            K::Previous => self.icon_prev(),
            K::Next => self.icon_next(),
            K::Select => "OK",
            K::NavBack | K::Back => "Back",
            K::NavHome | K::Home => "Home",
            _ => "",
        };
        let named = matches!(k, K::Home | K::Back | K::NavHome | K::NavBack);
        p.text(
            At(x, y, 2 * r - 6),
            &[label],
            if named {
                self.label(ink)
            } else {
                font(28, ink)
            },
        );
    }

    pub(super) fn keypad_page(&self, p: &mut Paint<'_>, only: bool) {
        let done = self.at_done();
        let bar = self.at_transport();
        let active = self.remote_state() == ACTIVE;
        let transport = if active {
            K::None
        } else {
            self.enabled(self.action_transport())
        };
        if !only {
            self.backdrop(p);
            if self.standalone() {
                p.text(
                    At(0, -183, 234),
                    &[self.source()],
                    Font {
                        spacing: 1,
                        ..font(16, self.status_ink())
                    },
                );
            } else {
                p.box_at(
                    done.bounds(),
                    self.corner(done.3 / 2),
                    self.button().unwrap_or(0x1d3941),
                    None,
                );
                let title = ["Done", "  /  ", self.active_label()];
                p.text(
                    At(done.0, done.1, done.2 - 12),
                    &title[..if self.can_navigation() { 3 } else { 1 }],
                    font(16, self.accent()),
                );
            }
        }
        for i in 0..9 {
            let k = self.pad_key(self.buttons(i));
            if k == K::None {
                continue;
            }
            let c = self.circles(i);
            let enabled = self.pad_enabled(k);
            p.hit(
                if enabled { k } else { K::None },
                Zone::Button(Point { x: c.0, y: c.1 }, c.2),
            );
            if !only {
                self.pad_button(p, c, k, enabled);
            }
        }
        p.hit(
            if self.standalone() {
                K::None
            } else {
                self.action_done()
            },
            done.zone(),
        );
        p.hit(transport, bar.zone());
        if only {
            return;
        }
        if active {
            p.text(
                At(bar.0, bar.1, bar.2),
                &[self.icon_bluetooth(), "  Direct control"],
                font(16, self.warning()),
            );
        } else if self.action_transport() != K::None {
            let lit = self.lit_key() == transport;
            let (fill, ink) = if transport == K::None {
                (0x162029, self.secondary())
            } else {
                (self.transport_fill(lit), self.transport_ink(lit))
            };
            p.box_at(bar.bounds(), self.corner(bar.3 / 2), fill, None);
            self.transport_label(
                p,
                At(bar.0, bar.1, bar.2 - 12),
                font(16, ink),
                self.action_transport(),
            );
        }
    }
}

//! The direct remote and player keypad share actions and labels. A blocked
//! circle still claims its footprint before either navigation rectangle.
use super::*;
use model::RemoteState;

impl Page<'_> {
    fn remote_caption(&self, p: &mut Paint<'_>, s: Sector, parts: &[&str]) {
        p.arc(
            s.edge(),
            s.thickness(),
            s.start(),
            s.end(),
            self.theme.highlight.unwrap_or(0x102c2d),
        );
        let Point { x, y } = s.label();
        p.text(At(x, y, 182), parts, self.label(self.theme.accent));
    }

    fn transport_label(&self, p: &mut Paint<'_>, at: At, style: Font, key: Key) {
        match key {
            Key::PlayOnly => p.text(at, &[glyphs::PLAY, "   Play"], style),
            Key::PauseOnly => p.text(at, &[glyphs::PAUSE, "   Pause"], style),
            _ => p.text(
                at,
                &[glyphs::PLAY, " ", glyphs::PAUSE, "   Play / Pause"],
                style,
            ),
        }
    }

    fn transport_ink(&self, lit: bool) -> Ink {
        if lit {
            self.theme.on_accent.unwrap_or(0x0a211e)
        } else {
            self.theme.accent
        }
    }
    fn transport_fill(&self, lit: bool) -> Ink {
        if lit {
            self.theme.accent
        } else {
            self.theme.highlight.unwrap_or(0x16423c)
        }
    }

    pub(super) fn remote_page(&self, p: &mut Paint<'_>, only: bool) {
        let actions = &self.face.pages.remote;
        let layout = &self.face.pages.layout.remote;
        let [north, east, south, west] = actions.regions.sectors;
        let active = self.face.remote == RemoteState::Active;
        let media = active && self.face.controls.playback;
        let top = if self.face.controls.navigation {
            actions.top
        } else {
            Key::None
        };
        let bottom = if active { actions.exit } else { actions.bottom };
        let hub = match self.face.remote {
            RemoteState::Unpaired => actions.unpaired,
            RemoteState::Saved => actions.saved,
            RemoteState::Ready => actions.ready,
            RemoteState::Active if media => actions.active,
            RemoteState::Active => Key::None,
        };
        p.hub(hub, actions.regions.center);
        let right = if media { actions.right } else { Key::None };
        let left = if media { actions.left } else { Key::None };
        for (key, sector) in [(top, north), (right, east), (bottom, south), (left, west)] {
            if key != Key::None {
                p.hit(key, sector.zone());
            }
        }
        if only {
            return;
        }
        self.backdrop(p);
        if top == Key::ControlShield {
            self.remote_caption(p, north, &["Control Shield"]);
        } else if !self.face.controls.navigation {
            let Point { x, y } = north.label();
            p.text(
                At(x, y, 228),
                &[glyphs::WIFI, "   No receiver"],
                Font::new(16, self.theme.warning),
            );
        }
        if active {
            self.ring_button(p, east, actions.right, right, false);
            self.ring_button(p, west, actions.left, left, false);
        }
        let edge = if active {
            self.theme.accent
        } else {
            self.theme.border.unwrap_or(0x314755)
        };
        p.circle(
            actions.regions.center,
            self.theme.background.unwrap_or(0x0a1118),
            Some(edge),
        );
        p.text(
            layout.heading,
            &[glyphs::BLUETOOTH, "  ", &layout.title],
            Font::new(16, self.theme.accent),
        );
        p.text(
            layout.source,
            &[&self.face.source],
            Font::new(32, self.theme.text),
        );
        if !active || actions.active != Key::None {
            let (fill, ink) = if hub == Key::None {
                (self.theme.button.unwrap_or(0x182d36), self.theme.secondary)
            } else {
                (self.transport_fill(active), self.transport_ink(active))
            };
            p.box_at(Rect(-108, -2, 216, 46), self.corner(23), fill, None);
            let style = self.label(ink);
            let at = At(0, 21, 202);
            match self.face.remote {
                RemoteState::Active => self.transport_label(p, at, style, Key::Play),
                RemoteState::Ready => p.text(at, &["Control ", &self.face.source], style),
                RemoteState::Saved => p.text(at, &["Connect ", &self.face.source], style),
                RemoteState::Unpaired => p.text(at, &["Pair a device"], style),
            }
        }
        let (msg, ink) = if self.face.notice.is_empty() {
            (self.face.detail.as_str(), self.theme.secondary)
        } else {
            (self.face.notice.as_str(), self.theme.accent)
        };
        p.text(layout.notice, &[msg], Font::new(14, ink));
        let label = if active {
            [glyphs::LEFT, "   Exit remote"]
        } else {
            [glyphs::SETTINGS, "   Devices"]
        };
        self.remote_caption(p, south, &label);
    }

    fn pad_key(&self, k: Key) -> Key {
        match (self.face.standalone_keypad, k) {
            (true, Key::NavBack) => Key::Back,
            (true, Key::NavHome) => Key::Home,
            _ => k,
        }
    }
    fn pad_enabled(&self, k: Key) -> bool {
        self.face.player_filter.allows(k)
            && if matches!(k, Key::Previous | Key::Next) {
                self.face.controls.playback
            } else {
                self.face.controls.navigation
            }
    }

    fn pad_button(&self, p: &mut Paint<'_>, c: Circle, k: Key, enabled: bool) {
        let Circle(x, y, r) = c;
        let selected = enabled && self.face.highlight == k;
        let lit = selected || (enabled && k == Key::Select);
        let (fill, ink) = if !enabled {
            (0x162029, 0x5c7180)
        } else if lit {
            (self.theme.accent, self.transport_ink(true))
        } else {
            (
                self.theme
                    .button
                    .unwrap_or(if x != 0 && y != 0 { 0x192733 } else { 0x1d3941 }),
                self.theme.text,
            )
        };
        p.box_at(
            Rect(x - r, y - r, 2 * r, 2 * r),
            r,
            fill,
            selected.then_some(self.theme.text),
        );
        let label = match k {
            Key::NavUp => glyphs::UP,
            Key::NavDown => glyphs::DOWN,
            Key::NavLeft => glyphs::LEFT,
            Key::NavRight => glyphs::RIGHT,
            Key::Previous => glyphs::PREV,
            Key::Next => glyphs::NEXT,
            Key::Select => "OK",
            Key::NavBack | Key::Back => "Back",
            Key::NavHome | Key::Home => "Home",
            _ => "",
        };
        let named = matches!(k, Key::Home | Key::Back | Key::NavHome | Key::NavBack);
        p.text(
            At(x, y, 2 * r - 6),
            &[label],
            if named {
                self.label(ink)
            } else {
                Font::new(28, ink)
            },
        );
    }

    pub(super) fn keypad_page(&self, p: &mut Paint<'_>, only: bool) {
        let pad = &self.face.pages.keypad;
        let done = pad.regions.done;
        let bar = pad.regions.transport;
        let active = self.face.remote == RemoteState::Active;
        let transport = if active {
            Key::None
        } else {
            self.face.enabled_key(pad.transport)
        };
        if !only {
            self.backdrop(p);
            if self.face.standalone_keypad {
                p.text(
                    At(0, -183, 234),
                    &[&self.face.source],
                    Font {
                        spacing: 1,
                        ..Font::new(16, self.status_ink())
                    },
                );
            } else {
                p.box_at(
                    done.bounds(),
                    self.corner(done.3 / 2),
                    self.theme.button.unwrap_or(0x1d3941),
                    None,
                );
                let title = ["Done", "  /  ", self.face.active.name()];
                p.text(
                    At(done.0, done.1, done.2 - 12),
                    &title[..if self.face.controls.navigation { 3 } else { 1 }],
                    Font::new(16, self.theme.accent),
                );
            }
        }
        for (&key, &c) in pad.keys.iter().zip(&pad.regions.circles) {
            let k = self.pad_key(key);
            if k == Key::None {
                continue;
            }
            let enabled = self.pad_enabled(k);
            p.hit(
                if enabled { k } else { Key::None },
                Zone::Button(Point { x: c.0, y: c.1 }, c.2),
            );
            if !only {
                self.pad_button(p, c, k, enabled);
            }
        }
        p.hit(
            if self.face.standalone_keypad {
                Key::None
            } else {
                pad.done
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
                &[glyphs::BLUETOOTH, "  Direct control"],
                Font::new(16, self.theme.warning),
            );
        } else if pad.transport != Key::None {
            let lit = self.face.highlight == transport;
            let (fill, ink) = if transport == Key::None {
                (0x162029, self.theme.secondary)
            } else {
                (self.transport_fill(lit), self.transport_ink(lit))
            };
            p.box_at(bar.bounds(), self.corner(bar.3 / 2), fill, None);
            self.transport_label(
                p,
                At(bar.0, bar.1, bar.2 - 12),
                Font::new(16, ink),
                pad.transport,
            );
        }
    }
}

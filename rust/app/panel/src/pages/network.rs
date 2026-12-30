use super::*;

impl Page<'_> {
    pub(super) fn network_page(&self, p: &mut Paint<'_>, only: bool, info: &model::NetworkInfo) {
        let layout = &self.face.pages.layout.network;
        let actions = &self.face.pages.network;
        p.0.inert();
        p.hit(actions.back, actions.bar.zone());
        if only {
            return;
        }
        self.backdrop(p);
        p.text(
            layout.heading,
            &[&layout.title],
            Font::new(24, self.theme.accent),
        );
        p.text(
            layout.wifi,
            &[&layout.wireless],
            Font::new(16, self.theme.secondary),
        );
        let At(x, y, w) = layout.signal;
        if w > 0
            && let Some(bars) = info.bars
        {
            let step = (w + 2) / 4;
            let left = x - (4 * step - 2) / 2;
            for i in 0..4 {
                let h = 6 + 4 * i;
                let ink = if i < i32::from(bars) {
                    self.theme.accent
                } else {
                    self.theme.track.unwrap_or(0x425864)
                };
                p.box_at(Rect(left + step * i, y + 9 - h, step - 2, h), 1, ink, None);
            }
        }
        let body = Font::new(20, self.theme.text);
        if info.ssid.is_empty() && info.hint.is_empty() {
            p.text(layout.checking, &[&layout.waiting], body);
        } else {
            let ssid = if info.ssid.is_empty() {
                layout.disconnected.as_str()
            } else {
                info.ssid.as_str()
            };
            p.text(layout.ssid, &[ssid], body);
            if info.ip.is_empty() {
                p.text(layout.ip, &[&layout.no_address], body);
            } else {
                p.text(layout.ip, &[layout.address.as_str(), "  ", &info.ip], body);
            }
        }
        let divider = |p: &mut Paint<'_>, At(x, y, w): At| {
            if w != 0 {
                p.box_at(
                    Rect(x - w / 2, y, w, 1),
                    0,
                    self.theme.border.unwrap_or(0x2b3b46),
                    None,
                );
            }
        };
        divider(p, layout.top_rule);
        if !info.hint.is_empty() {
            p.text(
                layout.off,
                &[&layout.disabled],
                Font::new(20, self.theme.secondary),
            );
            p.text(layout.hint, &[&info.hint], Font::new(16, self.theme.text));
        } else if !info.webmin.is_empty() {
            p.text(
                layout.instructions,
                &[&layout.open],
                Font::new(16, self.theme.secondary),
            );
            p.text(
                layout.webmin,
                &[&info.webmin],
                Font::new(20, self.theme.accent),
            );
            p.text(
                layout.login,
                &[&layout.sign_in],
                Font::new(16, self.theme.text),
            );
        }
        divider(p, layout.bottom_rule);
        p.text(
            layout.build,
            &[self.face.build_label],
            Font::new(16, self.theme.secondary),
        );
        self.navigation_bar(p, actions.bar, &[glyphs::LEFT, "   ", &layout.back]);
    }
}

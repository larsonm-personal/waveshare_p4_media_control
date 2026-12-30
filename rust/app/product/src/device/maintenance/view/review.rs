//! Proposed firmware, network and settings changes have distinct
//! approval screens. Only the matching buttons are offered.
use super::*;

impl Page {
    pub(super) fn update(&mut self, review: &Review, pages: &Layout, details: bool) {
        let t = self.style.dial;
        let app = &review.file.image;
        let current = &review.current;
        if details {
            self.line("Build details", 45, t.scene_size, t.text);
            self.line(
                format!("{}   /   {}", app.profile, app.channel),
                79,
                t.label_size,
                t.accent,
            );
            self.line(format!("IDF {}", app.sdk), 104, 16, t.text);
            self.line(
                format!(
                    "Layout {}     Settings {} - {}",
                    app.layout, app.first, app.last
                ),
                128,
                16,
                t.text,
            );
            self.line(
                format!("{} bytes    /    SHA-256", review.file.length),
                165,
                16,
                t.secondary,
            );
            let hex = review.sha256();
            for i in 0..2 {
                self.line(&hex[i * 32..(i + 1) * 32], 189 + i as i32 * 21, 16, t.text);
            }
            self.summary(&app.summary, 268, 62, 14);
            self.line("Signature check pending", 311, 16, t.warning);
            self.buttons(pages, Id::Details);
        } else {
            self.line(review.file.kind.name(), 45, 28, t.text);
            self.line(format!("Media puck   /   {}", app.board), 79, 16, t.text);
            self.line(
                format!("{}   /   {}", review.source.name(), app.channel),
                103,
                16,
                t.secondary,
            );
            let font = match app.version.len().max(current.version.len()) {
                0..=7 => 32,
                8..=10 => 22,
                _ => 18,
            };
            for (name, image, x, color) in [
                ("Current", current, -95, t.text),
                ("Proposed", app, 95, t.accent),
            ] {
                self.line(name, 137, t.label_size, t.secondary).x = x;
                self.line(&image.version, 169, font, color).x = x;
                self.line(&image.build, 199, 16, t.secondary).x = x;
            }
            self.line(&app.built, 226, 16, t.secondary);
            self.summary(&app.summary, 266, 44, 16);
            self.line("Signature check pending", 297, 16, t.warning);
            self.buttons(pages, Id::Review);
        }
    }
    pub(super) fn changes(&mut self, edit: &Changes, pages: &Layout) {
        let t = self.style.dial;
        match edit {
            Changes::Wifi {
                current,
                proposed,
                time_server,
                encrypted,
            } => {
                self.line("Wi-Fi setup", 70, 28, t.text);
                self.line("Current network", 116, 16, t.secondary);
                self.line(
                    if current.is_empty() {
                        "None saved"
                    } else {
                        current.as_str()
                    },
                    146,
                    t.label_size,
                    t.text,
                )
                .width = 395;
                self.line("Proposed network", 193, 16, t.secondary);
                self.line(proposed, 225, t.label_size, t.accent).width = 395;
                self.text(
                    if *encrypted {
                        "Device password verified"
                    } else {
                        "Password will be encrypted"
                    },
                    267,
                );
                let clock = match time_server {
                    Some(ip) => format!("NTP {ip}"),
                    None => "Time from DHCP".to_owned(),
                };
                let label = if cfg!(feature = "ota") {
                    format!("{clock} (simulated)")
                } else {
                    clock
                };
                self.line(label, 294, 16, t.secondary);
                self.buttons(pages, Id::Wifi);
            }
            Changes::Account { origin, links } => {
                self.line("Home Assistant", 88, 28, t.text);
                self.line(origin, 145, 16, t.text).width = 366;
                self.line(
                    format!("{} HA links", links.len()),
                    184,
                    t.label_size,
                    t.accent,
                );
                if links.is_empty() {
                    self.line("No assignments", 234, 16, t.text).width = 366;
                }
                for (i, link) in links.iter().enumerate().take(3) {
                    let text = if i == 2 {
                        links[2..].join("    /    ")
                    } else {
                        link.clone()
                    };
                    self.line(text, 220 + i as i32 * 24, 16, t.text).width = 366;
                }
                if cfg!(feature = "ota") {
                    self.line("Simulated server only", 301, 16, t.secondary);
                }
                self.buttons(pages, Id::Settings);
            }
            Changes::Forget => {
                self.line("Home Assistant", 88, 28, t.text);
                self.text("Forget token and links?", 173);
                self.line("Revoke the token in HA too", 236, 16, t.secondary);
                self.buttons(pages, Id::Forget);
            }
            Changes::Settings(names) => {
                self.line("Apply settings?", 113, 28, t.text);
                self.line("Changed files", 173, t.label_size, t.secondary);
                self.line(names, 212, 20, t.accent);
                self.text("The puck will restart", 268);
                self.buttons(pages, Id::Settings);
            }
        }
    }
}

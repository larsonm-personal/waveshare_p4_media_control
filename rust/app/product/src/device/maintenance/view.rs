use super::*;
use crate::{
    admin::Style,
    config::setup::{Button, Id, Layout},
};
#[derive(Clone, Copy, Default)]
pub struct Available {
    pub lan: bool,
    pub usb: bool,
    pub drive: bool,
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Field {
    #[default]
    Text,
    Percent,
    Countdown,
    Prompt,
}
pub struct Label {
    pub value: String,
    pub x: i32,
    pub y: i32,
    pub font: i32,
    pub color: u32,
    pub width: i32,
    pub height: i32,
    pub field: Field,
}
pub struct Page {
    pub style: Style,
    pub lines: Vec<Label>,
    pub buttons: Vec<Button>,
}
impl Login {
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.remaining / 60, self.remaining % 60)
    }
    pub fn prompt(&self) -> String {
        if self.retry != 0 {
            return format!("Try again in {} s", self.retry);
        }
        match self.status {
            403 => "Network refused",
            401 | 429 => "Try signing in again",
            _ => "Sign in through Webmin",
        }
        .into()
    }
}
impl Page {
    fn line(&mut self, text: impl Into<String>, y: i32, font: i32, color: u32) -> &mut Label {
        self.lines.push(Label {
            value: text.into(),
            x: 0,
            y,
            font,
            color,
            width: 0,
            height: 0,
            field: Field::Text,
        });
        self.lines.last_mut().unwrap()
    }
    fn text(&mut self, text: impl Into<String>, y: i32) {
        let t = self.style.dial;
        self.line(text, y, t.label_size, t.text);
    }
    fn summary(&mut self, text: &str, y: i32, height: i32, font: i32) {
        let s = if text.is_empty() {
            "No change summary"
        } else {
            text
        };
        let label = self.line(s, y, font, self.style.dial.text);
        label.width = 394;
        label.height = height;
    }
    fn buttons(&mut self, pages: &Layout, id: Id) {
        self.buttons.clone_from(&pages[id].buttons);
    }
    fn update(&mut self, review: &Review, pages: &Layout, details: bool) {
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
            self.line(review.file.kind, 45, 28, t.text);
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
    fn changes(&mut self, edit: &Changes, pages: &Layout) {
        let t = self.style.dial;
        match edit {
            Changes::Wifi {
                current,
                proposed,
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
                if cfg!(feature = "ota") {
                    self.line("Connection simulated", 294, 16, t.secondary);
                }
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
    fn lan(&mut self, s: &State, pages: &Layout, details: bool) {
        use Screen::*;
        let t = self.style.dial;
        let info = &s.login;
        if matches!(s.screen, Opening | Closing | SigningIn) {
            self.line("LAN admin", 132, 28, t.text);
            self.line(
                match s.screen {
                    Opening => "Opening HTTPS",
                    Closing => "Closing HTTPS",
                    _ => "Signing in",
                },
                212,
                t.scene_size,
                t.accent,
            );
            if s.screen == SigningIn {
                self.buttons(pages, Id::SigningIn);
            }
        } else if details && s.screen == Screen::Login {
            self.line("Certificate", 48, t.scene_size, t.text);
            self.line(format!("https://{}", info.endpoint), 80, 16, t.secondary);
            self.line("SHA-256", 115, 18, t.accent);
            for (i, digits) in info.fingerprint.as_bytes().chunks(4).take(16).enumerate() {
                self.line(
                    std::str::from_utf8(digits).unwrap_or(""),
                    150 + i as i32 / 4 * 32,
                    24,
                    t.text,
                )
                .x = i as i32 % 4 * 90 - 135;
            }
            self.buttons(pages, Id::Certificate);
            self.line(info.time(), 407, 18, t.accent).field = Field::Countdown;
        } else {
            self.line("LAN admin", 81, 28, t.text);
            self.line("Time remaining", 134, t.label_size, t.secondary);
            self.line(info.time(), 184, t.readout_size, t.accent).field = Field::Countdown;
            if s.screen == Armed {
                self.buttons(pages, Id::Sharing);
            } else {
                self.line(
                    info.prompt(),
                    240,
                    t.scene_size,
                    if info.status >= 400 {
                        t.warning
                    } else {
                        t.text
                    },
                )
                .field = Field::Prompt;
                self.buttons(pages, Id::Login);
            }
        }
    }
    pub fn make(
        style: Style,
        pages: &Layout,
        current: &Identity,
        s: &State,
        details: bool,
        enabled: Available,
    ) -> Self {
        use Screen::*;
        let t = style.dial;
        let mut p = Self {
            style,
            lines: Vec::new(),
            buttons: Vec::new(),
        };
        let drive = s.source == Source::Drive;
        match s.screen {
            Boot => {
                p.line("Checking startup", 215, 28, t.text);
                p.line(&current.version, 263, t.scene_size, t.accent);
            }
            Menu => {
                p.line("Setup & updates", 48, t.scene_size, t.text);
                p.line(
                    format!("{}   /   {}", current.version, current.build),
                    80,
                    16,
                    t.accent,
                );
                if enabled.lan {
                    p.line("Settings via LAN or USB", 125, t.label_size, t.secondary);
                } else {
                    p.line(
                        "Settings and firmware via USB",
                        151,
                        t.label_size,
                        t.secondary,
                    );
                }
                p.buttons(pages, Id::Menu);
                p.buttons.retain(|b| match b.action {
                    Action::Lan => enabled.lan,
                    Action::Usb => enabled.usb,
                    Action::Drive => enabled.drive,
                    _ => true,
                });
            }
            Mounting | Stopping | LoadingSettings | CheckingSettings | Applying | Restarting
            | Saving => {
                let text = match s.screen {
                    Mounting => "Preparing USB drive",
                    Stopping => "Stopping",
                    LoadingSettings => "Reading settings",
                    CheckingSettings => "Checking settings",
                    Applying => "Saving settings",
                    Restarting => "Saved. Restarting",
                    _ => "Saving Wi-Fi",
                };
                p.line(
                    text,
                    if matches!(s.screen, Mounting | Stopping) {
                        214
                    } else {
                        213
                    },
                    t.scene_size,
                    t.text,
                );
            }
            Opening | Closing | SigningIn | Login | Armed | Copied if s.source == Source::Lan => {
                p.lan(s, pages, details)
            }
            Opening | Closing | SigningIn | Login | Armed | Copied => {
                p.line(s.source.name(), 128, 28, t.text);
                if drive && s.screen == Armed {
                    p.line("Edit settings or Wi-Fi", 196, 20, t.accent);
                    p.text("or copy a firmware .bin", 235);
                    p.line("Then eject on the PC", 278, t.label_size, t.secondary);
                } else {
                    p.line(
                        if s.screen == Copied {
                            "File saved"
                        } else {
                            "Waiting for a file"
                        },
                        200,
                        t.scene_size,
                        t.accent,
                    );
                    p.text(
                        if s.screen == Copied {
                            "Eject on the PC to review"
                        } else {
                            "Use the USB uploader"
                        },
                        247,
                    );
                }
                p.buttons(pages, Id::Transfer);
            }
            WheelReview | WifiReview => {
                if let Some(edit) = &s.edits {
                    p.changes(edit, pages);
                }
            }
            Review => {
                if let Some(offer) = &s.review {
                    p.update(offer, pages, details);
                }
            }
            Receiving | Reading | Installing => {
                p.line(s.source.name(), 110, t.scene_size, t.text);
                p.text(
                    match s.screen {
                        Installing => "Verifying update",
                        Reading => "Reading drive",
                        _ if drive => "Copying to drive",
                        _ => "Writing other slot",
                    },
                    175,
                );
                if s.screen != Installing || drive {
                    p.line("0%", 245, t.readout_size, t.accent).field = Field::Percent;
                }
                if s.screen != Installing {
                    p.buttons(pages, Id::Transfer);
                }
            }
            Failed => {
                p.line(
                    if drive {
                        "USB drive stopped"
                    } else {
                        "Update stopped"
                    },
                    146,
                    28,
                    t.warning,
                );
                p.text(&s.failure, 208);
                p.line(
                    if drive {
                        "Return to the menu to retry"
                    } else {
                        "Current app retained"
                    },
                    252,
                    t.label_size,
                    t.secondary,
                );
                p.buttons(pages, Id::Failed);
            }
            Reboot => {
                p.line("Verified", 205, 28, t.accent);
                p.text("Restarting", 253);
            }
            Room | Live => {}
        }
        p
    }
}

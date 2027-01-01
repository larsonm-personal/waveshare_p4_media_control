mod review;
use super::*;
use puck_config::setup::{Button, Id, Layout};
use puck_webmin::Style;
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
impl LoginProgress {
    pub fn time(&self) -> String {
        format!("{:02}:{:02}", self.remaining / 60, self.remaining % 60)
    }
    pub fn warning(&self) -> bool {
        self.status >= 400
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
            self.line(info.progress.time(), 407, 18, t.accent).field = Field::Countdown;
        } else {
            self.line("LAN admin", 81, 28, t.text);
            self.line("Time remaining", 134, t.label_size, t.secondary);
            self.line(info.progress.time(), 184, t.readout_size, t.accent)
                .field = Field::Countdown;
            if s.screen == Armed {
                self.buttons(pages, Id::Sharing);
            } else {
                self.line(
                    info.progress.prompt(),
                    240,
                    t.scene_size,
                    if info.progress.warning() {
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
    fn menu(&mut self, current: &Identity, pages: &Layout, enabled: Available) {
        let t = self.style.dial;
        self.line("Setup & updates", 48, t.scene_size, t.text);
        self.line(
            format!("{}   /   {}", current.version, current.build),
            80,
            16,
            t.accent,
        );
        if enabled.lan {
            self.line(
                if cfg!(feature = "board") {
                    "Wi-Fi and local access"
                } else {
                    "Settings via LAN or USB"
                },
                125,
                t.label_size,
                t.secondary,
            );
        } else {
            self.line(
                "Settings and firmware via USB",
                151,
                t.label_size,
                t.secondary,
            );
        }
        self.buttons(pages, Id::Menu);
        if cfg!(feature = "board")
            && let Some(action) = self.buttons.iter_mut().find(|b| b.action == Action::Lan)
        {
            action.label = "Phone setup";
        }
        self.buttons.retain(|b| match b.action {
            Action::Lan => enabled.lan,
            Action::Usb => enabled.usb,
            Action::Drive => enabled.drive,
            _ => true,
        });
    }

    fn usb(&mut self, s: &State, pages: &Layout) {
        use Screen::*;
        let drive = s.source == Source::Drive;
        let t = self.style.dial;
        self.line(s.source.name(), 128, 28, t.text);
        if drive && s.screen == Armed {
            self.line("Edit settings or Wi-Fi", 196, 20, t.accent);
            self.text("or copy a firmware .bin", 235);
            self.line("Then eject on the PC", 278, t.label_size, t.secondary);
        } else {
            self.line(
                if s.screen == Copied {
                    "File saved"
                } else {
                    "Waiting for a file"
                },
                200,
                t.scene_size,
                t.accent,
            );
            self.text(
                if s.screen == Copied {
                    "Eject on the PC to review"
                } else {
                    "Use the USB uploader"
                },
                247,
            );
        }
        self.buttons(pages, Id::Transfer);
    }

    fn progress(&mut self, s: &State, pages: &Layout) {
        use Screen::*;
        let drive = s.source == Source::Drive;
        let t = self.style.dial;
        self.line(s.source.name(), 110, t.scene_size, t.text);
        self.text(
            match s.screen {
                Installing => "Verifying update",
                Reading => "Reading drive",
                _ if drive => "Copying to drive",
                _ => "Writing other slot",
            },
            175,
        );
        if s.screen != Installing || drive {
            self.line("0%", 245, t.readout_size, t.accent).field = Field::Percent;
        }
        if s.screen != Installing {
            self.buttons(pages, Id::Transfer);
        }
    }

    fn failed(&mut self, s: &State, pages: &Layout) {
        let drive = s.source == Source::Drive;
        let t = self.style.dial;
        self.line(
            if drive {
                "USB drive stopped"
            } else {
                "Update stopped"
            },
            146,
            28,
            t.warning,
        );
        self.text(&s.failure, 208);
        self.line(
            if drive {
                "Return to the menu to retry"
            } else {
                "Current app retained"
            },
            252,
            t.label_size,
            t.secondary,
        );
        self.buttons(pages, Id::Failed);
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
        match s.screen {
            Boot => {
                p.line("Checking startup", 215, 28, t.text);
                p.line(&current.version, 263, t.scene_size, t.accent);
            }
            Menu => p.menu(current, pages, enabled),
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
            Opening | Closing | SigningIn | Login | Armed | Copied => p.usb(s, pages),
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
            Receiving | Reading | Installing => p.progress(s, pages),
            Failed => p.failed(s, pages),
            Reboot => {
                p.line("Verified", 205, 28, t.accent);
                p.text("Restarting", 253);
            }
            Room | Live => {}
        }
        p
    }
}

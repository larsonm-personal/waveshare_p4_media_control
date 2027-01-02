//! Private controls share no action IDs with Webmin. Close the listener
//! before changing credentials and start with an empty session table.
use super::*;
use crate::platform::random;
use puck_profiles::reset;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Menu,
    #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
    Bluetooth,
    Certificate,
    Password,
    #[cfg(any(feature = "board", feature = "network-trial"))]
    Wireless,
    Erase,
    Confirm,
    Message(&'static str),
    Retry,
}
use Page::*;

pub(super) struct Prompt {
    page: Page,
    deadline: u64,
}

impl Room {
    pub(super) fn open_access(&mut self) {
        if self.card.visible() {
            return;
        }
        if self.idle().is_err() {
            self.access_page(Message("Finish the current control first"));
            return;
        }
        self.end_setup();
        self.access_page(Menu);
    }

    pub(super) fn certificate(&self, guard: &DisplayLock) {
        let card = &self.card;
        let hash = &self.settings.fingerprint;
        if hash.len() == 64 && hash.is_ascii() {
            for (line, row) in hash.as_bytes().as_chunks::<16>().0.iter().enumerate() {
                let groups = row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| std::str::from_utf8(b).unwrap_or_default())
                    .collect::<Vec<_>>();
                card.label(guard, -85 + line as i32 * 42, 20, &groups.join("  "));
            }
        } else {
            card.label(guard, -20, 20, "Connect Webmin to see its ID");
        }
    }

    fn access_page(&mut self, page: Page) {
        let guard = DisplayLock::take();
        let title = match page {
            Menu => "Identity and access",
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            Bluetooth => "Bluetooth",
            Certificate => "Webmin SHA-256",
            Password => "New password?",
            #[cfg(any(feature = "board", feature = "network-trial"))]
            Wireless => "Set up Wi-Fi?",
            Erase => "Factory reset?",
            Confirm => "Erase this setup?",
            Message(_) => "Puck setup",
            Retry => "Reset incomplete",
        };
        self.begin_card(&guard, title);
        self.access = Some(Prompt {
            page,
            deadline: now() + 90_000,
        });
        let card = &self.card;
        match page {
            Menu => {
                card.button(&guard, 1, (0, -82), 292, "Webmin certificate");
                #[cfg(not(feature = "emulator"))]
                card.button(&guard, 2, (0, -14), 292, "New Webmin password");
                #[cfg(feature = "emulator")]
                {
                    card.button(&guard, 2, (-68, -14), 204, "New password");
                    card.button(&guard, 6, (112, -14), 140, "IR practice");
                }
                #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
                {
                    card.button(&guard, 5, (-94, 54), 174, "Bluetooth");
                    card.button(&guard, 3, (94, 54), 174, "Factory reset");
                }
                #[cfg(not(any(feature = "hid-trial", feature = "board-ble")))]
                card.button(&guard, 3, (0, 54), 292, "Factory reset");
                #[cfg(any(feature = "board", feature = "network-trial"))]
                {
                    card.button(&guard, 0, (-82, 124), 142, "Back");
                    card.button(&guard, 4, (82, 124), 142, "Set Wi-Fi");
                }
                #[cfg(not(any(feature = "board", feature = "network-trial")))]
                card.button(&guard, 0, (0, 124), 180, "Back");
            }
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            Bluetooth => {
                #[cfg(any(feature = "hid-trial", feature = "ble-input"))]
                card.button(&guard, 1, (0, -48), 286, "Keyboard or clicker");
                #[cfg(any(feature = "hid-trial", feature = "ble-output"))]
                card.button(&guard, 2, (0, 28), 286, "Phone or Shield");
                card.button(&guard, 0, (0, 117), 180, "Back");
            }
            Certificate => {
                self.certificate(&guard);
                card.button(&guard, 0, (0, 125), 180, "Back");
            }
            #[cfg(any(feature = "board", feature = "network-trial"))]
            Wireless => {
                card.label(&guard, -80, 20, "Start a private network");
                card.label(&guard, -26, 20, "Disconnect the room");
                card.label(&guard, 20, 18, "Setup closes after five minutes");
                card.choice(&guard, "Start");
            }
            Password => {
                card.label(&guard, -76, 20, "Sign out every browser");
                card.label(&guard, -25, 20, "Keep room and pairings");
                card.label(&guard, 25, 18, "Read the new code in Network info");
                card.choice(&guard, "Replace");
            }
            Erase => {
                card.label(&guard, -86, 20, "Forget Wi-Fi and Webmin");
                card.label(&guard, -36, 20, "Remove pairings and links");
                card.label(&guard, 14, 20, "Restore the default room");
                card.choice(&guard, "Continue");
            }
            Confirm => {
                card.label(&guard, -80, 20, "Setup will be required");
                card.label(&guard, -28, 20, "Other USB files stay");
                card.label(&guard, 24, 18, "This cannot be undone");
                // Change the target between steps. A double tap cannot reset.
                card.button(&guard, 1, (-82, 117), 146, "Erase");
                card.button(&guard, 0, (82, 117), 146, "Cancel");
            }
            Message(body) => {
                card.label(&guard, -20, 20, body);
                card.button(&guard, 0, (0, 112), 186, "Done");
            }
            Retry => {
                card.label(&guard, -52, 20, "Webmin is offline");
                card.label(&guard, 0, 20, "Check storage or retry");
                card.button(&guard, 1, (0, 112), 186, "Retry");
            }
        }
    }

    pub(super) fn access_input(&mut self, web: &mut inbox::Listener, pressed: Option<usize>) {
        let Some(prompt) = &self.access else {
            return;
        };
        if now() >= prompt.deadline && prompt.page != Retry {
            self.close_access();
            return;
        }
        let Some(button) = pressed else {
            return;
        };
        match (prompt.page, button) {
            (Menu, 1) => self.access_page(Certificate),
            (Menu, 2) => self.access_page(Password),
            (Menu, 3) => self.access_page(Erase),
            #[cfg(feature = "emulator")]
            (Menu, 6) => {
                self.access = None;
                self.open_ir(now() + 180_000);
            }
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            (Menu, 5) => self.access_page(Bluetooth),
            #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
            (Bluetooth, 0) => self.access_page(Menu),
            #[cfg(any(feature = "hid-trial", feature = "ble-input"))]
            (Bluetooth, 1) => {
                self.access = None;
                self.open_bluetooth();
            }
            #[cfg(any(feature = "hid-trial", feature = "ble-output"))]
            (Bluetooth, 2) => {
                if self.player.is_some() {
                    self.access = None;
                    self.open_player();
                } else {
                    self.access_page(Message("Check private storage"));
                }
            }
            #[cfg(any(feature = "board", feature = "network-trial"))]
            (Menu, 4) => self.access_page(Wireless),
            #[cfg(any(feature = "board", feature = "network-trial"))]
            (Wireless, 1) => {
                if !Nvs::protected() {
                    self.access_page(Message("Protected storage required"));
                } else if self.idle().is_err() {
                    self.access_page(Message("Finish the current control first"));
                } else {
                    self.access = None;
                    self.open_phone(web);
                }
            }
            (Certificate, 0) => self.access_page(Menu),
            (Erase, 1) => self.access_page(Confirm),
            (Password, 1) => {
                if self.idle().is_err() {
                    self.access_page(Message("Finish the current control first"));
                    return;
                }
                self.replace_password(web);
            }
            (Confirm, 1) | (Retry, 1) => self.factory_reset(web),
            (Retry, _) => {}
            _ => self.close_access(),
        }
    }

    fn close_access(&mut self) {
        self.access = None;
        self.dismiss_card();
    }

    fn replace_password(&mut self, web: &mut inbox::Listener) {
        let network = self.settings.saved.network().to_owned();
        if network.is_empty() {
            self.access_page(Message("Connect to Wi-Fi first"));
            return;
        }
        self.end_setup();
        self.capture.discard();
        self.routes.clear();
        *web = inbox::Listener::Offline;
        let result = self
            .settings
            .saved
            .generate_login(&Nvs, &network, &random::bytes());
        Media::sync();
        *web = self.listener(false);
        self.access_page(Message(if result.is_ok() {
            "New password in Network info"
        } else {
            "Check protected storage"
        }));
    }

    fn factory_reset(&mut self, web: &mut inbox::Listener) {
        if self.idle().is_err() {
            self.access_page(Message("Finish the current control first"));
            return;
        }
        if reset::request(&Nvs).is_err() {
            self.access_page(Message("Cannot save reset request"));
            return;
        }
        Media::sync();
        self.end_setup();
        *web = inbox::Listener::Offline;
        self.devices.disconnect();
        self.capture.discard();
        self.routes.clear();
        #[cfg(feature = "board")]
        crate::platform::task::restart();
        #[cfg(feature = "emulator")]
        if self.reset_guest().is_ok() {
            *web = self.listener(true);
            self.close_access();
        } else {
            self.access_page(Retry);
        }
    }

    /// The simulated station is supplied by the virtual cable. Reopen it
    /// with a fresh login and certificate without resetting that cable.
    #[cfg(feature = "emulator")]
    fn reset_guest(&mut self) -> Result<()> {
        self.watch_cast(false).map_err(|p| p.message)?;
        let request = Settings::pending_reset()?.ok_or("Missing reset request")?;
        #[cfg(feature = "emulator")]
        {
            self.infrared.close();
            self.infrared.recorder = Default::default();
        }
        self.settings.complete_reset(request)?;
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        {
            self.player = player::Panel::load(&self.settings);
        }
        self.pairings = pairing::State::default();
        self.output.clear();
        self.history = History::default();
        self.snapshots = Snapshots::default();
        self.displayed_assets.clear();
        self.level_evidence = Default::default();
        self.reports = DeviceReports::default();
        self.recovery = Default::default();
        self.message.clear();
        self.pending = Update::default();
        self.watch = true;
        self.cursor.restored();
        self.settings.media.login_seed = Some(puck_profiles::Secret::new(random::bytes()));
        self.setup()?;
        self.observe(now());
        self.configure().map_err(|p| p.message)?;
        Ok(())
    }
}

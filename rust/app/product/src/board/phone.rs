//! A temporary, AP-only listener replaces the LAN owner. A click captured
//! while the join page was visible can never accept a later proposal.
use super::*;
use crate::{
    admin::{certificate::fingerprint, phone::Setup},
    platform::random,
};
use puck_profiles::{Credentials, Secret, wifi::setup::View};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Join,
    Certificate,
    Review(u32),
}

enum Listener {
    Starting { deadline: u64 },
    Ready(Setup),
}

struct Invite {
    listener: Listener,
    name: String,
    password: Secret<String>,
    shown: Screen,
}

pub(super) struct Visit {
    invite: Option<Invite>,
    finish: u64,
    #[cfg(feature = "network-trial")]
    previous: Option<Station>,
}

impl Room {
    pub(super) fn open_phone(&mut self, web: &mut inbox::Listener) {
        self.end_setup();
        let mut visit = Visit {
            invite: None,
            finish: 0,
            #[cfg(feature = "network-trial")]
            previous: (!self.network.ip.is_empty()).then(|| self.settings.media.station.clone()),
        };
        // Retire all subscriptions even if the radio has not obtained its
        // first lease yet. Only a physical restart rejoins a household LAN.
        *web = inbox::Listener::Offline;
        self.devices.disconnect();
        let result = self
            .apply_lease(web, Station::default(), None, "Phone setup")
            .and_then(|()| Self::invitation());
        match result {
            Ok(invite) => {
                let guard = DisplayLock::take();
                self.begin_card(&guard, "Phone setup");
                self.card
                    .label(&guard, -15, 20, "Starting private Wi-Fi...");
                self.card.button(&guard, 0, (0, 112), 186, "Cancel");
                visit.invite = Some(invite);
            }
            Err(_) => self.end_phone(&mut visit, "Setup unavailable"),
        }
        self.phone = Some(visit);
    }

    fn invitation() -> Result<Invite> {
        let name = format!("Puck-{}", random::ticket::<4>());
        let password = Credentials::generate(&random::bytes());
        #[cfg(feature = "board")]
        if !wireless::start_access_point(&name, &password) {
            return Err("Cannot start phone setup".into());
        }
        Ok(Invite {
            listener: Listener::Starting {
                deadline: now() + 10_000,
            },
            name,
            password,
            shown: Screen::Join,
        })
    }

    fn phone_server(&mut self, network: &Station) -> Result<Setup> {
        let identity = self.settings.saved.identity(&Nvs)?;
        self.settings.fingerprint = fingerprint(&identity.certificate)?;
        Media::sync();
        Setup::start(network, identity)
    }

    fn show_invite(&mut self, invite: &Invite, url: &str) {
        let guard = DisplayLock::take();
        self.begin_card(&guard, "Join on your phone");
        let card = &self.card;
        card.label(&guard, -94, 20, &invite.name);
        card.label(&guard, -49, 18, "Wi-Fi password with hyphens");
        card.label(&guard, -14, 20, &invite.password);
        card.label(&guard, 38, 20, url);
        card.choice(&guard, "Certificate");
    }

    fn offer(&mut self, ssid: &str, time: Option<std::net::Ipv4Addr>, code: u32) {
        let guard = DisplayLock::take();
        self.begin_card(&guard, "Join this Wi-Fi?");
        self.card.label(&guard, -86, 20, ssid);
        let clock = time.map_or_else(
            || "Time from router".into(),
            |ip| format!("Time server {ip}"),
        );
        self.card.label(&guard, -44, 18, &clock);
        self.card
            .label(&guard, 3, 18, "Check the code on your phone");
        self.card.label(&guard, 46, 32, &format!("{code:06}"));
        self.card.choice(&guard, "Save");
    }

    pub(super) fn phone_input(&mut self, web: &mut inbox::Listener, pressed: Option<usize>) {
        let Some(mut visit) = self.phone.take() else {
            return;
        };
        let Some(invite) = &mut visit.invite else {
            if now() < visit.finish {
                self.phone = Some(visit);
                return;
            }
            #[cfg(feature = "board")]
            {
                let _ = web;
                crate::platform::task::restart()
            }
            #[cfg(feature = "network-trial")]
            {
                self.dismiss_card();
                // Without a prior lease, wait for a new radio observation.
                // The setup address must never become a room address.
                if let Some(station) = visit.previous
                    && self.apply_lease(web, station, Some(3), "").is_err()
                {
                    self.record("Check network settings.");
                }
                return;
            }
        };

        // Let the event loop bring up the interface and its DHCP server.
        // Stay responsive to local cancellation while the network starts.
        let server = match &invite.listener {
            Listener::Starting { deadline } => {
                #[cfg(feature = "board")]
                let network = wireless::access_point(&invite.name);
                #[cfg(feature = "network-trial")]
                let network = Some(Station {
                    ssid: invite.name.clone(),
                    ..self.trial_link.clone()
                });
                if pressed == Some(0) {
                    self.end_phone(&mut visit, "Wi-Fi unchanged");
                } else if now() >= *deadline {
                    self.end_phone(&mut visit, "Setup unavailable");
                } else if let Some(network) = network {
                    match self.phone_server(&network) {
                        Ok(server) => {
                            self.show_invite(invite, &server.url);
                            invite.listener = Listener::Ready(server);
                        }
                        Err(_) => self.end_phone(&mut visit, "Setup unavailable"),
                    }
                }
                self.phone = Some(visit);
                return;
            }
            Listener::Ready(server) => server,
        };
        let session = server.session.clone();
        let mut shared = session.lock().unwrap();
        let t = now();
        let decision = match shared.view(t) {
            View::Closed => Some(None),
            View::Review { code, ssid, clock } if invite.shown != Screen::Review(code) => {
                invite.shown = Screen::Review(code);
                self.offer(ssid, clock, code);
                None
            }
            View::Review { code, .. } => pressed.map(|button| (button == 1).then_some(code)),
            View::Waiting => match (invite.shown, pressed) {
                (Screen::Join, Some(0)) => Some(None),
                (Screen::Join, Some(1)) => {
                    let guard = DisplayLock::take();
                    self.begin_card(&guard, "Setup SHA-256");
                    self.certificate(&guard);
                    self.card.button(&guard, 0, (0, 125), 180, "Back");
                    invite.shown = Screen::Certificate;
                    None
                }
                (Screen::Certificate, Some(0)) => {
                    invite.shown = Screen::Join;
                    self.show_invite(invite, &server.url);
                    None
                }
                _ => None,
            },
        };
        if let Some(accepted) = decision {
            let next = shared.close(now(), accepted);
            drop(shared);
            // Never join the server while holding its mailbox.
            visit.invite = None;
            let message = match next {
                None => "Wi-Fi unchanged",
                Some(candidate) => {
                    if candidate.save(&Nvs).is_ok() {
                        Media::sync();
                        #[cfg(feature = "network-trial")]
                        if let Some(station) = &mut visit.previous {
                            station.ssid = candidate.network;
                        }
                        "Wi-Fi saved"
                    } else {
                        "Check protected storage"
                    }
                }
            };
            self.end_phone(&mut visit, message);
        }
        self.phone = Some(visit);
    }

    fn end_phone(&mut self, visit: &mut Visit, message: &str) {
        visit.invite = None;
        #[cfg(feature = "board")]
        sdk::media_wifi_close_ap();
        let guard = DisplayLock::take();
        self.begin_card(&guard, "Phone setup");
        self.card.label(&guard, -20, 20, message);
        self.card.label(&guard, 34, 18, "Reconnecting...");
        visit.finish = now() + 1800;
    }
}

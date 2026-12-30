//! Bring Webmin and equipment subscriptions up together on a usable lease.
//! A lease change retires the previous browser and its pending approvals.
use super::*;
use puck_profiles::account::Access;

static LEASE: Mutex<Option<Station>> = Mutex::new(None);

pub(super) fn update_lease(station: &Station) {
    *LEASE.lock().unwrap() = Some(station.clone());
}

pub(super) fn local(host: &str) -> bool {
    LEASE
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|station| station.local(host))
}

impl Access for Nvs {
    fn station(&self) -> Option<Station> {
        LEASE.lock().unwrap().clone()
    }
}

impl Room {
    pub(super) fn setup(&mut self) -> Result<()> {
        let media = &mut self.settings.media;
        let saved = &mut self.settings.saved;
        let sta = &media.station;
        // The first login needs the boot seed at most once. Drop it as
        // soon as a stored login exists, including on subsequent boots.
        if saved.has_login() {
            media.login_seed = None;
        } else if !sta.ssid.is_empty() {
            let seed = media.login_seed.as_ref().ok_or("No first login seed")?;
            saved.generate_login(&Nvs, &sta.ssid, seed)?;
            media.login_seed = None;
        }
        if sta.lan(saved.network()).is_none() {
            self.network = NetworkInfo {
                #[cfg(feature = "emulator")]
                hint: "Connect to the configured Wi-Fi".into(),
                #[cfg(feature = "board")]
                hint: wireless::hint(&media.radio).into(),
                ..NetworkInfo::default()
            };
            return Ok(());
        }
        self.network = NetworkInfo {
            ssid: sta.ssid.clone(),
            ip: sta.host(),
            bars: media.bars,
            ..NetworkInfo::default()
        };
        self.connect_equipment()
    }

    pub(super) fn listener(&self, first: bool) -> inbox::Listener {
        if self.network.ip.is_empty() {
            inbox::Listener::Offline
        } else {
            inbox::Listener::begin(first)
        }
    }

    pub(super) fn start_web(&mut self, web: &mut inbox::Listener) {
        let Some(result) = web.poll(now(), || {
            #[cfg(feature = "network-trial")]
            recovery::attempt(self.frame.page)?;
            inbox::open(&mut self.settings)
        }) else {
            return;
        };
        self.pending.network_changed = true;
        let first = match result {
            Ok(first) => first,
            Err(reason) => {
                let hint = match reason.as_str() {
                    "Cannot start HTTPS" => "Retrying HTTPS listener",
                    "Invalid identity" => "Check Webmin identity",
                    "Network not approved" => "Check Wi-Fi approval",
                    _ => "Retrying Webmin setup",
                };
                // Never log a private profile or material from a failed TLS setup.
                if self.network.hint != hint {
                    self.record(hint);
                    hint.clone_into(&mut self.network.hint);
                }
                return;
            }
        };
        self.network.hint.clear();
        self.network.webmin = format!("https://{}:{}", self.network.ip, crate::admin::web::PORT);
        if first {
            self.pending.input = Some(Action::Page(Tab::Network));
        }
        Media::sync();
        println!("Webmin ready");
    }

    #[cfg(feature = "board")]
    pub(super) fn poll_board(&mut self, web: &mut inbox::Listener) -> Result<()> {
        let radio = &mut self.settings.media.radio;
        if let Some((station, bars)) = wireless::poll(radio, now()) {
            let hint = wireless::hint(radio);
            self.apply_lease(web, station, bars, hint)?;
        }
        Ok(())
    }

    #[cfg(any(feature = "board", feature = "network-trial"))]
    pub(super) fn apply_lease(
        &mut self,
        web: &mut inbox::Listener,
        station: Station,
        bars: Option<u8>,
        hint: &str,
    ) -> Result<()> {
        if station == self.settings.media.station {
            if bars != self.network.bars {
                self.settings.media.bars = bars;
                self.network.bars = bars;
                self.pending.network_changed = true;
            }
            if station.ssid.is_empty() && self.network.hint != hint {
                hint.clone_into(&mut self.network.hint);
                self.pending.network_changed = true;
            }
            return Ok(());
        }
        let t = now();
        // Revoke the old subscription generations before waiting for the
        // server task. A direct address or mask change is a full disconnect.
        self.controls.fetch_add(1, Ordering::AcqRel);
        controls::takeover();
        self.control_browser = None;
        *LEASE.lock().unwrap() = None;
        self.devices.disconnect();
        self.capture.discard();
        self.watch_cast(false).map_err(|p| p.message)?;
        self.end_setup();
        self.cancel_attempt();
        self.pairings.candidates.clear();
        self.pairings.enrollment = None;
        self.pairings.open_form.clear();
        self.dial.cancel_level(t);
        self.dial.direct.configure(&self.dial.model, t);
        self.dial.observe_switches(&mut [], 0, t);
        self.level_evidence = Default::default();
        self.cursor.disconnected();
        let run = self.cursor.run();
        self.pending = Update {
            refresh: true,
            network_changed: true,
            scene: (run != 0).then_some(SceneEvent {
                run,
                kind: SceneUpdate::Disconnected,
            }),
            ..Update::default()
        };
        // Drop the request receiver before joining the TLS task, so a
        // handler awaiting a controller response is released immediately.
        *web = inbox::Listener::Offline;
        update_lease(&station);
        self.settings.media.station = station;
        self.settings.media.bars = bars;
        self.network = NetworkInfo {
            hint: hint.into(),
            ..NetworkInfo::default()
        };
        if !self.settings.media.station.ssid.is_empty() {
            #[cfg(feature = "board")]
            if !sdk::media_wifi_clock() {
                self.record("Check network time settings for HTTPS.");
            }
            let first = !self.settings.saved.has_login();
            let ssid = &self.settings.media.station.ssid;
            let allowed = if !first && self.settings.saved.network() != ssid {
                self.settings.saved.allow_network(&Nvs, ssid)
            } else {
                Ok(())
            };
            if let Err(error) = allowed.and_then(|_| self.setup()) {
                // Leave a new lease eligible on the next radio observation.
                self.settings.media.station = Station::default();
                update_lease(&self.settings.media.station);
                self.devices.disconnect();
                self.network = NetworkInfo {
                    hint: "Retrying network setup".into(),
                    ..NetworkInfo::default()
                };
                self.observe(t);
                return Err(error);
            }
            *web = self.listener(first);
        }
        self.observe(t);
        Ok(())
    }
}

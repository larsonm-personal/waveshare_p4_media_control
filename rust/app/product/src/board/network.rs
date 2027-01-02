//! Bring Webmin and equipment subscriptions up together on a usable lease.
//! A lease change retires the previous browser and its pending approvals.
use super::*;
use puck_equipment::recovery::{Retry, Web};
use puck_profiles::account::Access;

static LEASE: Mutex<Option<Station>> = Mutex::new(None);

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

impl Settings {
    // A radio observation cannot authorize a new network. The board radio
    // gets its configuration from the locally approved Wi-Fi record.
    fn station_approved(&self) -> bool {
        let sta = &self.media.station;
        #[cfg(feature = "board")]
        let configured = self.media.radio.configured();
        // The virtual cable supplies the initial fixture before phone setup.
        // Subsequent leases must match the saved login until a local save.
        #[cfg(feature = "emulator")]
        let wifi = match puck_profiles::wifi::Settings::load(&Nvs) {
            Ok(wifi) => wifi,
            Err(_) => return false,
        };
        #[cfg(feature = "emulator")]
        let configured = match &wifi {
            Some(settings) => &settings.network,
            None if self.saved.has_login() => self.saved.network(),
            None => &sta.ssid,
        };
        sta.lan(configured).is_some()
    }
}

impl Room {
    pub(super) fn setup(&mut self) -> Result<()> {
        let approved = self.settings.station_approved();
        let media = &mut self.settings.media;
        let saved = &mut self.settings.saved;
        if saved.has_login() {
            media.login_seed = None;
        }
        if !approved {
            *LEASE.lock().unwrap() = None;
            media.station = Station::default();
            media.bars = None;
            self.recovery.lease(now(), false);
            self.network = NetworkInfo {
                #[cfg(feature = "emulator")]
                hint: "Connect to the configured Wi-Fi".into(),
                #[cfg(feature = "board")]
                hint: wireless::hint(&media.radio).into(),
                ..NetworkInfo::default()
            };
            return Ok(());
        }
        let sta = &media.station;
        if !saved.has_login() {
            let seed = media.login_seed.as_ref().ok_or("No first login seed")?;
            saved.generate_login(&Nvs, &sta.ssid, seed)?;
            media.login_seed = None;
        } else if saved.network() != sta.ssid {
            saved.allow_network(&Nvs, &sta.ssid)?;
        }
        *LEASE.lock().unwrap() = Some(sta.clone());
        self.network = NetworkInfo {
            ssid: sta.ssid.clone(),
            ip: sta.host(),
            bars: media.bars,
            ..NetworkInfo::default()
        };
        self.recovery.lease(now(), true);
        self.connect_equipment()
    }

    pub(super) fn listener(&mut self, first: bool) -> inbox::Listener {
        if self.network.ip.is_empty() {
            inbox::Listener::Offline
        } else {
            self.recovery.listener(now(), Web::Starting);
            inbox::Listener::begin(first)
        }
    }

    pub(super) fn start_web(&mut self, web: &mut inbox::Listener) {
        let t = now();
        let Some(result) = web.poll(t, || {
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
                let (retry, hint) = match reason.as_str() {
                    "Cannot start HTTPS" => (Retry::Https, "Retrying HTTPS listener"),
                    "Invalid identity" => (Retry::Identity, "Check Webmin identity"),
                    "Network not approved" => (Retry::Approval, "Check Wi-Fi approval"),
                    _ => (Retry::Setup, "Retrying Webmin setup"),
                };
                self.recovery.listener(t, Web::Retry(retry));
                // Never log a private profile or material from a failed TLS setup.
                if self.network.hint != hint {
                    self.record(hint);
                    hint.clone_into(&mut self.network.hint);
                }
                return;
            }
        };
        self.recovery.listener(t, Web::Ready);
        self.network.hint.clear();
        self.network.webmin = format!(
            "https://{}",
            crate::admin::web::authority(&self.settings.media.station)
        );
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
            let media = &mut self.settings.media;
            if station != media.station {
                media.clock = Default::default();
            }
            if !station.ssid.is_empty() {
                media.clock.poll(now(), || sdk::media_wifi_clock());
            }
            self.apply_lease(web, station, bars, hint)?;
        }
        Ok(())
    }

    #[cfg(any(feature = "board", feature = "network-trial", feature = "hid-trial"))]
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
        #[cfg(any(feature = "hid-trial", feature = "board-ble"))]
        self.bluetooth_network_change();
        if station.ssid.is_empty() {
            self.recovery.lease(t, false);
        }
        // Revoke the old subscription generations before waiting for the
        // server task. A direct address or mask change is a full disconnect.
        self.controls.fetch_add(1, Ordering::AcqRel);
        controls::takeover();
        self.control_browser = None;
        *LEASE.lock().unwrap() = None;
        self.devices.disconnect();
        // The listener can restart between paints with the login button
        // in the same place. Retire its private reveal and queued taps now.
        self.password
            .update(&DisplayLock::take(), None, &self.settings.saved, t);
        self.capture.discard();
        #[cfg(feature = "emulator")]
        self.close_ir();
        self.routes.clear();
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
        self.settings.media.station = station;
        self.settings.media.bars = bars;
        self.network = NetworkInfo {
            hint: hint.into(),
            ..NetworkInfo::default()
        };
        if !self.settings.media.station.ssid.is_empty() {
            let first = !self.settings.saved.has_login();
            if let Err(error) = self.setup() {
                self.recovery.setup_failed(now());
                // Leave a new lease eligible on the next radio observation.
                self.settings.media.station = Station::default();
                *LEASE.lock().unwrap() = None;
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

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
    fn local(&self, host: &str) -> bool {
        local(host)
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
            let seed = media.login_seed.take().ok_or("No first login seed")?;
            saved.generate_login(&Nvs, &sta.ssid, &seed)?;
        }
        if sta.lan(saved.network()).is_none() {
            self.network = NetworkInfo {
                hint: "Connect to the configured Wi-Fi".into(),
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

    pub(super) fn serve(&mut self, first: bool) -> Option<inbox::Dashboard> {
        if self.network.ip.is_empty() {
            self.record("Webmin unavailable. Connect to the configured Wi-Fi.");
            return None;
        }
        let dashboard = match inbox::open(&mut self.settings) {
            Ok(server) => server,
            Err(_) => {
                self.record("Webmin unavailable. Check network settings.");
                return None;
            }
        };
        self.network.webmin = format!("https://{}:{}", self.network.ip, crate::admin::web::PORT);
        let mut update = if first {
            Update::page(Tab::Network)
        } else {
            Update::default()
        };
        update.network_changed = true;
        if let Err(e) = self.advance(update, 0, None) {
            self.record(e.message);
        }
        Media::sync();
        println!("Webmin ready");
        Some(dashboard)
    }

    #[cfg(feature = "board")]
    pub(super) fn poll_board(&mut self, web: &mut Option<inbox::Dashboard>) -> Result<()> {
        let t = now();
        let Some((station, bars)) = wireless::poll(&mut self.settings.media.radio, t) else {
            return Ok(());
        };
        if station == self.settings.media.station {
            if bars != self.network.bars {
                self.settings.media.bars = bars;
                self.network.bars = bars;
                self.pending.network_changed = true;
            }
            return Ok(());
        }
        // Drop the request receiver before joining the TLS task, so a
        // handler awaiting a controller response is released immediately.
        *web = None;
        self.end_setup();
        self.cancel_attempt();
        self.pairings.candidates.clear();
        self.pending.pairing = None;
        self.capture.discard();
        self.control_browser = None;
        controls::takeover();
        update_lease(&station);
        self.settings.media.station = station;
        self.settings.media.bars = bars;
        if self.settings.media.station.ssid.is_empty() {
            self.devices.disconnect();
            self.pairings.enrollment = None;
            self.cursor.disconnected();
            self.network = NetworkInfo {
                hint: "Waiting for Wi-Fi".into(),
                ..NetworkInfo::default()
            };
        } else {
            let first = !self.settings.saved.has_login();
            let ssid = self.settings.media.radio.configured();
            if !first && self.settings.saved.network() != ssid {
                self.settings.saved.allow_network(&Nvs, ssid)?;
            }
            self.setup()?;
            *web = self.serve(first);
        }
        self.observe(t);
        self.pending.network_changed = true;
        self.pending.refresh = true;
        Ok(())
    }
}

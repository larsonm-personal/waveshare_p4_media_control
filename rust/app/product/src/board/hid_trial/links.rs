//! The test cable can remove and restore only its own original lease.
//! It cannot install a network, choose a destination or replay a key.
use super::*;

static WIFI: Mutex<Option<bool>> = Mutex::new(None);

pub(super) fn accept(packet: &[u8]) -> bool {
    let [0, b'W', online @ 0..=1] = *packet else {
        return false;
    };
    *WIFI.lock().unwrap() = Some(online != 0);
    WAKE.signal();
    true
}

impl Room {
    pub(in crate::board) fn trial_network(&mut self, web: &mut inbox::Listener) -> Result<()> {
        let update = WIFI.lock().unwrap().take();
        let station = match update {
            Some(false) if self.links.station.is_none() => {
                self.links.station = Some(self.settings.media.station.clone());
                Station::default()
            }
            Some(true) => {
                let Some(saved) = self.links.station.take() else {
                    return Ok(());
                };
                saved
            }
            _ => return Ok(()),
        };
        let bars = (!station.ssid.is_empty()).then_some(4);
        self.apply_lease(web, station, bars, "Trial offline")
    }
}

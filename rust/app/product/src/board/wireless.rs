//! ESP-IDF wakes the room on disconnect. Sampling, deadlines and retries
//! are shared with the deterministic host traces.
use super::{Nvs, Station, WAKE, sdk::*};
use crate::platform::station::{bars, current};
use puck_policy::network::{Association, Connection};
use puck_profiles::wifi;
use std::sync::atomic::{AtomicBool, Ordering};

static LOST: AtomicBool = AtomicBool::new(false);
pub fn lost() {
    LOST.store(true, Ordering::Release);
    WAKE.signal();
}

pub fn start() -> Association {
    let Ok(Some(settings)) = wifi::Settings::load(&Nvs) else {
        return Association::default();
    };
    let pass = settings.password;
    let configured = settings.network;
    // SAFETY: the adapter checks both byte lengths, copies the credentials
    // into wifi_config_t and retains neither slice.
    let started = unsafe {
        media_wifi_start(
            configured.as_ptr(),
            configured.len(),
            pass.as_ptr(),
            pass.len(),
        )
    };
    if started {
        lost();
    }
    Association::new(configured, started)
}

pub fn poll(radio: &mut Association, now: u64) -> Option<(Station, Option<u8>)> {
    let lost = LOST.swap(false, Ordering::AcqRel);
    match radio.poll(now, lost, current, || esp_wifi_connect() == 0)? {
        Connection::Offline => Some((Station::default(), None)),
        Connection::Online { station, rssi } => Some((station, Some(bars(rssi)))),
    }
}

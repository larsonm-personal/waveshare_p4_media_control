//! The disconnect callback only wakes the owner. The room owns the
//! station, all SDK calls and the clock used for both wait deadlines.
use super::{Nvs, Station, WAKE, sdk::*};
use crate::platform::station::{bars, current};
use puck_policy::network::{Association, Connection, Phase, Radio};
use puck_profiles::wifi;
use std::sync::atomic::{AtomicBool, Ordering};

static LOST: AtomicBool = AtomicBool::new(false);
pub fn lost() {
    LOST.store(true, Ordering::Release);
    WAKE.signal();
}

struct Adapter;

fn initialize(settings: &wifi::Settings) -> bool {
    let ssid = &settings.network;
    let pass = &settings.password;
    let clock = settings.time_server.map(u32::from).unwrap_or(0);
    // SAFETY: the adapter checks both byte lengths, copies the credentials
    // into wifi_config_t and retains neither slice. Only the room starts it.
    unsafe { media_wifi_start(ssid.as_ptr(), ssid.len(), pass.as_ptr(), pass.len(), clock) }
}

impl Radio for Adapter {
    fn start(&mut self, network: &str) -> bool {
        // A retry never keeps plaintext in the scheduler or switches networks.
        let Ok(Some(settings)) = wifi::Settings::load(&Nvs) else {
            return false;
        };
        settings.network == network && initialize(&settings)
    }
    fn sample(&mut self) -> Option<(Station, i32)> {
        current()
    }
    fn connect(&mut self) -> bool {
        esp_wifi_connect() == 0
    }
    fn disconnect(&mut self) {
        // An already disconnected station also needs a new join attempt.
        esp_wifi_disconnect();
    }
}

pub fn start() -> Association {
    let Ok(Some(settings)) = wifi::Settings::load(&Nvs) else {
        return Association::default();
    };
    let started = initialize(&settings);
    Association::new(settings.network, started)
}

pub fn hint(radio: &Association) -> &'static str {
    match radio.phase() {
        Phase::Disabled if !Nvs::protected() => "Protected storage required",
        Phase::Disabled => "Configure Wi-Fi in setup",
        Phase::Starting => "Retrying radio startup",
        Phase::Waiting => "Retrying Wi-Fi",
        Phase::Joining => "Joining Wi-Fi",
        Phase::Address => "Waiting for an address",
        Phase::Online => "",
    }
}

pub fn poll(radio: &mut Association, now: u64) -> Option<(Station, Option<u8>)> {
    let lost = LOST.swap(false, Ordering::AcqRel);
    match radio.poll(now, lost, &mut Adapter)? {
        Connection::Offline => Some((Station::default(), None)),
        Connection::Online { station, rssi } => Some((station, Some(bars(rssi)))),
    }
}

pub fn start_access_point(name: &str, password: &str) -> bool {
    // SAFETY: both text slices remain valid for the synchronous SDK copy.
    unsafe { media_wifi_ap(name.as_ptr(), name.len(), password.as_ptr(), password.len()) }
}

pub fn access_point(name: &str) -> Option<Station> {
    let mut address = [0; 4];
    let mut mask = [0; 4];
    // SAFETY: both outputs have exactly four bytes and are disjoint.
    if !unsafe { media_wifi_ap_read(address.as_mut_ptr(), mask.as_mut_ptr()) } {
        return None;
    }
    Some(Station {
        interface: "ap".into(),
        ssid: name.into(),
        address,
        mask,
    })
}

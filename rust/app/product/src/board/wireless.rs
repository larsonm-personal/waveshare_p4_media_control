use super::{Nvs, Station, WAKE, sdk::*};
use crate::platform::station::current;
use crate::private::wifi;
use std::sync::atomic::{AtomicBool, Ordering};

static LOST: AtomicBool = AtomicBool::new(false);
pub fn lost() {
    LOST.store(true, Ordering::Release);
    WAKE.signal();
}

#[derive(Default)]
pub struct Radio {
    pub configured: String,
    started: bool,
    retry: u64,
    count: u32,
    check: u64,
}
impl Radio {
    pub fn start() -> Self {
        let Ok(Some(settings)) = wifi::Settings::load(&Nvs) else {
            return Self::default();
        };
        let pass = settings.password;
        let configured = settings.network;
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
        Self {
            configured,
            started,
            ..Self::default()
        }
    }
    pub fn poll(&mut self, now: u64) -> Option<(Station, i32)> {
        if !self.started {
            return None;
        }
        let lost = LOST.swap(false, Ordering::AcqRel);
        if now < self.check && !lost {
            return None;
        }
        self.check = now + 2000;
        if !lost
            && let Some((sta, rssi)) = current()
            && sta.lan(&self.configured).prefix > 0
        {
            self.retry = 0;
            self.count = 0;
            let bars = crate::platform::station::bars(rssi);
            return Some((sta, bars));
        }
        if lost && self.retry == 0 {
            self.retry = now + 1000;
        }
        if self.retry != 0 && now >= self.retry {
            self.retry = 0;
            self.count += 1;
            if self.count <= 5 && unsafe { esp_wifi_connect() } != 0 {
                self.retry = now + 3000;
            }
        }
        Some((Station::default(), -1))
    }
}

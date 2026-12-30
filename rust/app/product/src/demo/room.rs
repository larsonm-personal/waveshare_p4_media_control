use super::*;
use crate::platform::{station, store::Nvs};
use puck_config::files::factory;
use puck_dial::model::{Face, Key, NetworkInfo, Screen, View};
use puck_sim::{self as sim, Options, switches::Saved};
use puck_storage::wheel;
use std::sync::Arc;

pub(super) struct Room {
    dial: Box<sim::Dial>,
    next_network: u64,
    last_state: String,
    last_readings: String,
}
impl Room {
    pub fn new() -> Result<Self> {
        println!("Simulated room. No live equipment commands.");
        let mut model = factory().model.clone();
        wheel::load_display(&Nvs, &mut Arc::make_mut(&mut model).policy)?;
        let options = Options {
            display: Some(Box::new(|s| wheel::save_display(&Nvs, s).is_ok())),
            restore: Some(Box::new(|| {
                let stock = &factory().model;
                wheel::save_display(&Nvs, &stock.policy).ok()?;
                Some(stock.clone().into())
            })),
            save_draft: Some(Box::new(|scene| {
                println!("DRAFT {}", sim::switches::monitor_line(scene));
                Saved::Exported
            })),
            ..Options::default()
        };
        let mut dial = Box::new(sim::Dial::create(model, now(), options, None));
        dial.power.allow_sleep = false;
        dial.face.network = Some(NetworkInfo::default());
        dial.face.sync_settings();
        dial.report_switches();
        Ok(Self {
            dial,
            next_network: 0,
            last_state: String::new(),
            last_readings: String::new(),
        })
    }
    fn network(&mut self, time: u64) -> bool {
        let f = &mut self.dial.face;
        if f.view != View::Network || f.screen != Screen::Awake {
            self.next_network = 0;
            return false;
        }
        if time < self.next_network {
            return false;
        }
        self.next_network = time + 3000;
        let mut n = NetworkInfo {
            hint: "This firmware has no Webmin server".into(),
            ..NetworkInfo::default()
        };
        if let Some((s, rssi)) = station::current()
            && s.lan(&s.ssid).is_some()
        {
            n.ip = s.host();
            n.ssid = s.ssid;
            n.bars = Some(station::bars(rssi));
        }
        f.network = Some(n);
        true
    }
}
impl Dial for Room {
    fn face(&self) -> &Face {
        &self.dial.face
    }
    fn press(&mut self, k: Key, time: u64) {
        self.dial.press(k, time);
    }
    fn turn(&mut self, steps: i32, time: u64) -> bool {
        self.dial.turn(steps, time)
    }
    fn scroll(&mut self, pixels: i32, time: u64) {
        self.dial.scroll(pixels, time);
    }
}
impl Exercise for Room {
    fn poll(&mut self, line: Option<&str>, time: u64) -> bool {
        if let Some(line) = line {
            self.dial.room_event(line, time);
            self.last_state.clear();
        }
        let dirty = self.dial.tick(time);
        self.network(time) || dirty
    }
    fn report(&mut self) {
        let dial = &mut self.dial;
        report(&mut dial.run.host.log);
        let state = dial.report();
        if state != self.last_state {
            println!("{state}");
            self.last_state = state;
        }
        let readings = dial.readings(now());
        if readings != self.last_readings {
            println!("READINGS\t{readings}");
            self.last_readings = readings;
        }
    }
    fn ready(&mut self) {
        // Start only the co-processor link. No station or Webmin listener.
        unsafe extern "C" {
            fn knob_wireless_init() -> i32;
        }
        // The vendor retries SDIO startup when no co-processor answers.
        // The simulated room must keep processing input while it waits.
        let attempt = crate::platform::task::start("wireless", 8192, 1, || {
            // SAFETY: this is the only SDIO initializer. The demo never starts a
            // competing station or HTTP server.
            if unsafe { knob_wireless_init() } != 0 {
                println!("Wireless link unavailable");
            }
        });
        if attempt.is_err() {
            println!("Wireless task unavailable");
        }
    }
}

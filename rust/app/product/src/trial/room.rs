use super::*;
use crate::device::usb::Volume;
use crate::platform::{flash::REMOTES, task};
use puck_config::files::LocalEdit;
use puck_dial::model::{Key, Restore, Screen as Light};
use puck_policy::shortcuts::{Modifiers, Trigger};
use puck_sim::{self as sim, Options, switches::Saved};
use puck_storage::wheel::Wheel;

pub struct Room {
    pub dial: Box<sim::Dial>,
    pub keyboard: sim::KeyboardProbe,
    last_state: String,
    last_readings: String,
    memory: memory::Memory,
    rejoin: u64,
    pub online: bool,
}
impl Room {
    pub fn load() -> (Self, Controller) {
        let mut wheel = Wheel::new(Nvs, Arc::new(REMOTES));
        wheel.boot(|| Volume::mount(true)?.publish_handsets(true, None));
        let cfg = wheel.installed.model.clone();
        let failed = wheel.reset_failed();
        let saved = memory::recall(&cfg);
        let storage = Arc::new(Mutex::new(wheel));
        let display = storage.clone();
        let restore = storage.clone();
        let keys = storage.clone();
        let options = Options {
            display: Some(Box::new(move |s| {
                display
                    .lock()
                    .unwrap()
                    .save_local(&LocalEdit {
                        display: Some(*s),
                        ..Default::default()
                    })
                    .is_ok()
            })),
            restore: Some(Box::new(move || {
                restore.lock().unwrap().request_reset().ok()?;
                task::restart()
            })),
            save_draft: Some(Box::new(|scene| {
                println!("DRAFT {}", sim::switches::monitor_line(scene));
                Saved::Exported
            })),
            ..Default::default()
        };
        let mut dial = Box::new(sim::Dial::create(cfg, now(), options, saved.as_ref()));
        dial.edit_shortcuts(Box::new(move |list| {
            let ok = keys.lock().unwrap().save_shortcuts(list).is_ok();
            println!(
                "OTA shortcut stack {} saved={}",
                task::stack_left(),
                u8::from(ok)
            );
            ok
        }));
        dial.power.allow_sleep = false;
        dial.face.reset_stock_files = true;
        if failed {
            dial.face.restore = Restore::Failed;
        }
        dial.report_switches();
        let mut room = Self {
            dial,
            keyboard: Default::default(),
            last_state: String::new(),
            last_readings: String::new(),
            memory: Default::default(),
            rejoin: 0,
            online: true,
        };
        room.report();
        (room, Controller::new(storage))
    }
    pub fn keyboard(&mut self, packet: &str, time: u64) -> bool {
        let k = &mut self.keyboard;
        let dial = &mut self.dial;
        let old = dial.face.view;
        let ctrl = k.ctrl;
        let plain = k.event(packet);
        if ctrl != k.ctrl {
            dial.shortcut_editor().control(k.ctrl, time);
        }
        if let Some(t) = k.shortcut {
            if let Some(trigger) = Trigger::new(t.usage, Modifiers::from_keys(t.ctrl, t.shift)) {
                dial.shortcut(trigger, time);
            }
        } else if let Some(usage) = plain.filter(|u| *u != 0) {
            let key = dial.face.keyboard(usage.into());
            if key != Key::None {
                dial.press(key, time);
            }
        } else {
            if matches!(packet, "array" | "bitmap" | "drop") {
                println!("{}", k.status);
            }
            return old != dial.face.view;
        }
        true
    }
    pub fn power(&mut self, time: u64) {
        let d = &mut self.dial;
        let dark = d.power.screen == Light::Dark;
        d.press(Key::Power, time);
        d.run.host.log.line(
            time,
            if dark {
                "PWR woke the display"
            } else {
                "PWR pressed. Display already awake"
            },
        );
    }
    pub fn change(&mut self, name: &str, time: u64) {
        self.online = name == "online";
        self.rejoin = if name == "joining" { time + 3000 } else { 0 };
        self.dial.run.set_connected(self.online, time);
        println!("OTA station {name}");
    }
    pub fn event(&mut self, command: &str, time: u64) {
        self.last_state.clear();
        if assistant::event(&mut self.dial, command, time) {
            return;
        }
        match command {
            "n" => self.change(if self.online { "noip" } else { "online" }, time),
            "rejoin" => self.change("joining", time),
            "outlets" => {
                let d = &mut self.dial.devices;
                d.service = !d.service;
                println!(
                    "OTA switches {}",
                    if d.service { "online" } else { "offline" }
                );
            }
            _ => {
                self.dial.room_event(command, time);
            }
        }
    }
    pub fn tick(&mut self, time: u64) -> bool {
        if self.rejoin != 0 && time >= self.rejoin {
            self.change("online", time);
        }
        self.dial.tick(time)
    }
    pub fn report(&mut self) {
        let d = &mut self.dial;
        for (at, msg) in d.run.host.log.drain() {
            println!("OUTPUT [{at} ms] SIM  {msg}");
        }
        let state = d.report();
        if state != self.last_state {
            println!("{state}");
            self.last_state = state;
        }
        let readings = d.readings(now());
        if readings != self.last_readings {
            println!("READINGS\t{readings}");
            self.last_readings = readings;
        }
        self.memory.record(d);
    }
}

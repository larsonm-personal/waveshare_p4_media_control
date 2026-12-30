//! Console and scenario controls for the demonstration room.
use super::{Dial, TvLink};
use crate::{
    room,
    sim::{Fault, switch_trial},
};
use puck_policy::model::{Key, Scene, Screen, View};

impl Dial {
    pub fn room_event(&mut self, line: &str, now: u64) -> bool {
        let d = &mut self.devices;
        let (command, arg) = match line.split_once(' ') {
            Some((name, value)) => (name, Some(value)),
            None => (line, None),
        };
        match (command, arg) {
            ("n", None) => self.run.set_connected(!self.run.host.connected(), now),
            ("i", None) => d.remote_input(now, &mut self.run.host.log),
            ("h", None) => d.remote_quieter(now, &mut self.run.host.log),
            ("l", None) => d.drop_level_reply(now, &mut self.run.host.log),
            ("cec", Some(name)) => {
                let Some(link) = TvLink::named(name).filter(|v| *v != d.link) else {
                    return true;
                };
                let guard = self.cfg.linked_tv || link != TvLink::Independent;
                if d.pending().is_none() && self.run.change_guard(guard) {
                    d.link = link;
                    self.run
                        .host
                        .log
                        .line(now, format!("HDMI-CEC. {}", link.description()));
                } else {
                    self.run
                        .host
                        .log
                        .line(now, "HDMI-CEC unchanged. Wait for the room to be ready.");
                }
            }
            ("s", Some(test)) => {
                let Some((slot, mode)) = switch_test(test, self.cfg.switches().len()) else {
                    return false;
                };
                d.set_fault(mode, slot);
                self.run.host.log.line(now, d.test_label(&self.cfg));
            }
            _ => return false,
        }
        true
    }
    pub fn readings(&self, now: u64) -> String {
        self.home.readings(&self.run, now)
    }
    pub fn report_switches(&self) {
        for (i, r) in self.cfg.switches().iter().enumerate() {
            println!(
                "SWITCH {i} {} {}",
                u8::from(i == self.devices.slot),
                r.label
            );
        }
    }
    pub fn open_picker(&mut self) {
        if !self.cfg.switches().is_empty() {
            self.selection = Some(self.devices.slot);
        }
    }
    pub fn move_picker(&mut self, next: bool) {
        let count = self.cfg.switches().len();
        if let Some(i) = &mut self.selection
            && count > 0
        {
            *i = if next {
                (*i + 1) % count
            } else if *i == 0 {
                count - 1
            } else {
                *i - 1
            };
        }
    }
    pub fn apply_test(&mut self, mode: Fault, now: u64) {
        if self.cfg.switches().is_empty() {
            return;
        }
        self.devices
            .set_fault(mode, self.selection.take().unwrap_or(self.devices.slot));
        self.run
            .host
            .log
            .line(now, self.devices.test_label(&self.cfg));
        self.refresh(now);
    }
}
pub fn switch_test(text: &str, count: usize) -> Option<(usize, Fault)> {
    let (slot, name) = text.split_once(' ')?;
    if !slot.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let i = slot.parse::<usize>().ok()?;
    if i >= count {
        return None;
    }
    Some((i, Fault::named(name)?))
}
impl Dial {
    pub fn reading(&self, now: u64) -> bool {
        self.run.host.connected()
            && (self.devices.player.waiting(now) || self.devices.pending().is_some())
    }
    pub fn pending(&self, now: u64) -> bool {
        self.run.host.pending()
            || self.run.goals.compression.pending()
            || self.volume.pending()
            || self.reading(now)
    }
    pub fn phase(&self, now: u64) -> &'static str {
        use room::Phase::*;
        if self.run.goals.compression.pending() || (!self.run.host.pending() && self.reading(now)) {
            return "reading";
        }
        if !self.run.host.pending() && self.volume.pending() {
            return "volume";
        }
        match self.run.host.status().phase {
            Ready if self.ir.active(now) => "preview",
            Ready => "ready",
            Send => "send",
            Confirming => "confirming",
            Missing => "missing",
            Settling => "settling",
            Lead => "lead",
            Finishing => "finishing",
            Skipped => "skipped",
            Failed => "failed",
        }
    }
    pub fn source(&self, now: u64) -> &'static str {
        let h = &self.run.host;
        if !h.connected() {
            "Offline"
        } else if self.face.active == Scene::Off && !h.off(now) && !h.pending() {
            if h.controls(now).volume {
                "Receiver"
            } else {
                "Unknown"
            }
        } else {
            self.face.active.name()
        }
    }
    pub fn page(&self) -> &'static str {
        if self.face.screen == Screen::Dark {
            return "Dark";
        }
        match self.face.view {
            View::Keypad => "Keypad",
            View::Scenes => "Scenes",
            View::Settings => "Settings",
            View::Choices => "Choices",
            View::Switches => "Switches",
            _ => "Home",
        }
    }
    pub fn retry_test(&mut self, line: &str, now: &mut u64) -> bool {
        if !self.run.host.connected() || self.pending(*now) {
            return false;
        }
        let test = if line == "f" && !self.cfg.switches().is_empty() {
            Some((self.devices.slot, Fault::Stuck))
        } else {
            line.strip_prefix("f ")
                .and_then(|v| switch_test(v, self.cfg.switches().len()))
        };
        let Some((slot, mode)) = test else {
            self.run.host.log.line(
                *now,
                "Retry test unavailable. Choose a configured switch and mode.",
            );
            return false;
        };
        switch_trial(
            &self.cfg,
            self.devices.clone(),
            slot,
            mode,
            now,
            &mut self.run.host.log,
        );
        if self.face.screen == Screen::Awake {
            self.power.accept(*now, Key::Wake, false);
        }
        self.tick(*now)
    }
    pub fn report(&self) -> String {
        let host = &self.run.host;
        let devices = &self.devices;
        let zone = &devices.avr.zone;
        let on = zone.power == media_clients::denon::Power::On;
        let next = host.routes.next(room::route_key(&zone.input));
        let can_change = devices.pending().is_none() && self.run.can_reconfigure();
        format!(
            "ROOM {} {} {} {} {} {} {} {}",
            u8::from(host.connected()),
            u8::from(on),
            u8::from(on && !next.is_empty() && next != zone.input),
            u8::from(devices.drop_next),
            devices.slot,
            devices.fault.name(),
            devices.link.name(),
            u8::from(can_change)
        )
    }
}

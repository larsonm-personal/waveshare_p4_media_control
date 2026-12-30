//! The room model runs on both the desktop and the P4 demonstration build.
mod equipment;
mod volume;
pub use volume::Volume;
mod home;
use crate::{
    config::{Config, SceneTarget},
    room::*,
};
pub use equipment::*;
pub use home::*;
use media_clients::denon::Command as Avr;
use std::sync::Arc;

pub trait SwitchPort {
    fn start_scene(&mut self);
    fn lost_link(&mut self) {
        self.start_scene();
    }
    fn activate(&mut self, role: &str) -> bool;
    fn sample(
        &mut self,
        seen: &mut State,
        online: bool,
        lights: &mut Lights,
        log: &mut Log,
        now: u64,
    ) -> Command;
    fn poll(&mut self, step: Decision, now: u64) -> Option<&'static str>;
}

pub struct Run {
    pub host: Host,
    pub goals: Manual,
    pub outlets: Option<Box<dyn SwitchPort>>,
}
impl Run {
    pub fn new(cfg: Arc<Config>, linked: bool) -> Self {
        Self {
            host: Host::new(cfg.clone(), linked),
            goals: Manual::new(cfg),
            outlets: None,
        }
    }
    pub fn can_reconfigure(&self) -> bool {
        self.host.can_reconfigure() && !self.goals.accessories.pending()
    }
    pub fn change_guard(&mut self, linked: bool) -> bool {
        if !self.can_reconfigure() {
            return false;
        }
        self.host.linked = linked;
        true
    }
    pub fn set_connected(&mut self, online: bool, now: u64) {
        if self.host.connected() == online {
            return;
        }
        self.host.set_connected(online, now);
        if let Some(p) = &mut self.outlets {
            p.start_scene();
        }
        if !online {
            self.goals.cancel(now, &mut self.host.log, "Disconnected");
        }
    }
    fn started(&mut self, now: u64) {
        if let Some(p) = &mut self.outlets {
            p.start_scene();
        }
        self.goals.cancel(now, &mut self.host.log, "Scene selected");
    }
    pub fn select(&mut self, t: &SceneTarget, now: u64) {
        if self.host.select(t, now, 0) {
            self.started(now);
        }
    }
    pub fn retry(&mut self, now: u64) -> bool {
        if !self.host.retry(now) {
            return false;
        }
        self.started(now);
        true
    }
    /// Read once. Allow at most one submission, keeping the device slot
    /// occupied until the previous write leaves the synthetic transport.
    pub fn tick(&mut self, devices: &mut Equipment, now: u64) {
        let h = &mut self.host;
        if !h.connected() {
            return;
        }
        devices.read(&mut h.seen, now);
        let equipment = devices.pending().unwrap_or_default();
        let switches = self.outlets.as_mut().map_or(equipment, |p| {
            p.sample(
                &mut h.seen,
                devices.service,
                &mut self.goals.lights,
                &mut h.log,
                now,
            )
        });
        h.discard_earlier();
        let waiting = if equipment.device == Device::None {
            switches
        } else {
            equipment
        };
        if let Some(p) = &mut self.outlets
            && self.goals.accessories.pending()
        {
            let step = self
                .goals
                .accessories
                .poll(&h.seen, now, waiting, &mut h.log);
            if let Some(channel) = p.poll(step, now) {
                self.goals.accessories.sent(now, &mut h.log, channel, false);
            }
        } else {
            let setting = h.advance(
                &devices.avr.view(),
                waiting,
                devices.linked_change,
                now,
                None,
            );
            let step = h.status();
            let send = step.phase == Phase::Send;
            let channel = if let Some(p) = &mut self.outlets
                && (!send || step.command.device == Device::Outlet)
            {
                p.poll(step, now)
            } else if send {
                devices.submit(step.command, &h.target.input, setting, now)
            } else {
                None
            };
            if let Some(channel) = channel {
                h.dispatched(now, channel);
            }
        }
        h.receiver_pending = devices.receiver_pending();
        h.input_pending = devices
            .pending()
            .is_some_and(|cmd| cmd.device == Device::Input);
        h.routed = h.route(now);
        devices.player.read(h.routed, now, &mut h.player);
        if self.goals.compression.pending() && devices.pending().is_none() {
            let r = h.available(now).then_some(&devices.avr);
            if let (Some(level), _) = self.goals.compression.poll(r, now, &mut h.log, true) {
                let setting = Avr::Compression(level);
                let cmd = Command {
                    device: Device::Audio,
                    setting: Some(AudioSetting::Compression),
                    ..Default::default()
                };
                if let Some(channel) = devices.submit(cmd, "", Some(setting), now) {
                    self.goals.compression.sent(now, &mut h.log, channel, false);
                }
            }
        }
    }
}

pub fn switch_trial(
    cfg: &Arc<Config>,
    mut copy: Equipment,
    slot: usize,
    mode: Fault,
    now: &mut u64,
    log: &mut Log,
) {
    let Some(role) = cfg.switches().get(slot) else {
        return;
    };
    let label = &role.label;
    let target = cfg.targets.iter().find(|t| {
        t.switches
            .before
            .iter()
            .chain(&t.switches.after_route)
            .any(|v| v.slot == slot && !v.on)
    });
    let Some(goal) = target else {
        log.line(
            *now,
            format!("Retry test unavailable. No scene turns off {label}."),
        );
        return;
    };
    let mut run = Run::new(cfg.clone(), copy.link != TvLink::Independent);
    copy.set_fault(Fault::Normal, slot);
    copy.outlets[slot] = Power::On;
    run.tick(&mut copy, *now);
    copy.set_fault(mode, slot);
    log.line(
        *now,
        format!("Retry test started. {label} {}.", mode.name()),
    );
    run.select(goal, *now);
    while run.host.pending() {
        *now += 125;
        run.tick(&mut copy, *now);
    }
    for (time, line) in run.host.log.drain() {
        log.line(time, line);
    }
    log.line(*now, "Retry test ended. Original scene unchanged.");
}
mod dial;
pub mod switches;
pub use dial::*;
#[cfg(any(feature = "fixtures", feature = "hid-demo"))]
mod keyboard;
#[cfg(any(feature = "fixtures", feature = "hid-demo"))]
pub use keyboard::KeyboardProbe;
#[cfg(any(feature = "fixtures", feature = "hid-demo"))]
pub mod hid;

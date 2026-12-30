//! A simulated transport owns its target and completion time through a
//! scene change. Keep the actual value beside the action that will use it.
use super::{Equipment, Fault, TvLink, avr_power};
use avr_control::{Command as Avr, Input};
use puck_room::{AudioSetting, Command, OutletCommand, Power, setting_for};

#[derive(Debug, Clone)]
enum Change {
    Receiver(bool),
    Television(bool),
    Input(Box<str>),
    Audio(AudioSetting, Avr),
    Outlet { target: OutletCommand, stuck: bool },
}

#[derive(Debug, Clone)]
pub(super) struct Pending {
    change: Change,
    due: u64,
}

impl Pending {
    pub(super) fn outlet_mut(&mut self) -> Option<&mut OutletCommand> {
        if let Change::Outlet { target, .. } = &mut self.change {
            Some(target)
        } else {
            None
        }
    }

    pub(super) fn command(&self) -> Command {
        match self.change {
            Change::Receiver(on) => Command::Receiver { on },
            Change::Television(on) => Command::Tv { on },
            Change::Input(_) => Command::SelectInput,
            Change::Audio(setting, _) => Command::Audio(setting),
            Change::Outlet { target, .. } => Command::Outlet(target),
        }
    }
}

impl Equipment {
    pub fn pending(&self) -> Option<Command> {
        self.pending.as_ref().map(Pending::command)
    }

    pub fn receiver_pending(&self) -> bool {
        match self.pending() {
            Some(Command::Receiver { .. }) => true,
            Some(Command::Tv { .. }) => self.link != TvLink::Independent,
            _ => false,
        }
    }

    pub fn submit(
        &mut self,
        command: Command,
        input: &str,
        setting: Option<Avr>,
        now: u64,
    ) -> Option<&'static str> {
        if self.pending.is_some() {
            return None;
        }
        let mut delay = 125;
        let change = match command {
            Command::None | Command::Observe(_) => return None,
            Command::Receiver { on } => Change::Receiver(on),
            Command::Tv { on } => Change::Television(on),
            Command::SelectInput => {
                if input.is_empty() {
                    return None;
                }
                if Input::from_source(input) == Some(Input::CableSat) {
                    delay = 750;
                }
                Change::Input(input.into())
            }
            Command::Audio(key) => {
                let value = setting?;
                if setting_for(value) != Some(key) {
                    return None;
                }
                Change::Audio(key, value)
            }
            Command::Outlet(target) => {
                let index = usize::from(target.slot);
                self.outlets.get(index)?;
                if index == self.slot && self.fault == Fault::Slow {
                    delay = 2000;
                }
                Change::Outlet {
                    target,
                    stuck: index == self.slot && self.fault == Fault::Stuck,
                }
            }
        };
        self.pending = Some(Pending {
            change,
            due: now.saturating_add(delay),
        });
        Some(match command {
            Command::Outlet(_) => "Home Assistant model",
            Command::Tv { .. } => "LG webOS model",
            _ => "Denon model",
        })
    }

    pub(super) fn complete(&mut self, now: u64) {
        self.linked_change = false;
        let Some(write) = self.pending.take_if(|p| now >= p.due) else {
            return;
        };
        match write.change {
            Change::Receiver(on) => self.avr.zone.power = avr_power(on),
            Change::Television(on) => {
                self.tv = Power::from(on);
                if self.link == TvLink::Both || (self.link == TvLink::Standby && !on) {
                    let result = avr_power(on);
                    self.linked_change = self.avr.zone.power != result;
                    self.avr.zone.power = result;
                }
            }
            Change::Input(input) => self.choose_input(&input),
            Change::Audio(_, setting) => self.apply_audio(setting),
            Change::Outlet {
                target,
                stuck: false,
            } => {
                self.outlets[usize::from(target.slot)] = Power::from(target.on);
            }
            Change::Outlet { stuck: true, .. } => {}
        }
    }
}

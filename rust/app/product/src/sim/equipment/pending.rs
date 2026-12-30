//! A single outstanding command models the transport. Acceptance fixes
//! the payload and the completion time, including simulated faults.
use super::{Equipment, Fault, TvLink, avr_power};
use crate::room::{Command, Device, Power};
use media_clients::denon::{Command as Avr, Input};

#[derive(Debug, Clone)]
enum Change {
    Receiver,
    Television,
    Input(Box<str>),
    Audio(Avr),
    Outlet,
    Stuck,
}

#[derive(Debug, Clone)]
pub(super) struct Pending {
    pub(super) command: Command,
    change: Change,
    due: u64,
}

impl Equipment {
    pub fn pending(&self) -> Option<Command> {
        self.pending.as_ref().map(|write| write.command)
    }

    pub fn receiver_pending(&self) -> bool {
        self.pending().is_some_and(|command| {
            command.device == Device::Receiver
                || (command.device == Device::Tv && self.link != TvLink::Independent)
        })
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
        let change = match command.device {
            Device::None | Device::TvInput => return None,
            Device::Receiver => Change::Receiver,
            Device::Tv => Change::Television,
            Device::Input => {
                if Input::from_source(input) == Some(Input::CableSat) {
                    delay = 750;
                }
                Change::Input(input.into())
            }
            Device::Audio => Change::Audio(setting?),
            Device::Outlet => {
                let index = usize::from(command.slot);
                self.outlets.get(index)?;
                if index == self.slot && self.fault == Fault::Stuck {
                    Change::Stuck
                } else {
                    if index == self.slot && self.fault == Fault::Slow {
                        delay = 2000;
                    }
                    Change::Outlet
                }
            }
        };
        self.pending = Some(Pending {
            command,
            change,
            due: now.saturating_add(delay),
        });
        Some(match command.device {
            Device::Outlet => "Home Assistant model",
            Device::Tv => "LG webOS model",
            _ => "Denon model",
        })
    }

    pub(super) fn complete(&mut self, now: u64) {
        self.linked_change = false;
        let Some(write) = self.pending.take_if(|p| now >= p.due) else {
            return;
        };
        let cmd = write.command;
        match write.change {
            Change::Receiver => self.avr.zone.power = avr_power(cmd.power == Power::On),
            Change::Television => {
                self.tv = cmd.power;
                if self.link == TvLink::Both
                    || (self.link == TvLink::Standby && self.tv == Power::Off)
                {
                    let result = avr_power(self.tv == Power::On);
                    self.linked_change = self.avr.zone.power != result;
                    self.avr.zone.power = result;
                }
            }
            Change::Input(input) => self.choose_input(&input),
            Change::Audio(setting) => self.apply_audio(setting),
            Change::Outlet => self.outlets[usize::from(cmd.slot)] = cmd.power,
            Change::Stuck => {}
        }
    }
}

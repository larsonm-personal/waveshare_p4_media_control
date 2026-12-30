//! A diagnostic names a subject without granting a write. Only an
//! outlet has a role slot and only an audio change names a setting.
use super::{AudioSetting, Power, Readings};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Device {
    #[default]
    None,
    Receiver,
    Tv,
    Input,
    Outlet,
    Audio,
    TvInput,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OutletCommand {
    pub slot: u8,
    pub on: bool,
    pub optional: bool,
    pub group: u16,
}

impl OutletCommand {
    pub const fn new(slot: u8, on: bool) -> Self {
        Self {
            slot,
            on,
            optional: false,
            group: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Command {
    #[default]
    None,
    /// Missing evidence, changed state or a diagnostic. Never submitted.
    Observe(Device),
    Receiver {
        on: bool,
    },
    Tv {
        on: bool,
    },
    /// The selected scene owns the resolved receiver input name.
    SelectInput,
    Outlet(OutletCommand),
    /// The value is taken from the same scene revision as its setting.
    Audio(AudioSetting),
}

impl Command {
    pub fn device(self) -> Device {
        match self {
            Self::None => Device::None,
            Self::Observe(device) => device,
            Self::Receiver { .. } => Device::Receiver,
            Self::Tv { .. } => Device::Tv,
            Self::SelectInput => Device::Input,
            Self::Outlet(_) => Device::Outlet,
            Self::Audio(_) => Device::Audio,
        }
    }

    /// The public scene report uses unknown for a non-power action.
    pub fn power(self) -> Power {
        match self {
            Self::Receiver { on } | Self::Tv { on } => on.into(),
            Self::Outlet(outlet) => outlet.on.into(),
            _ => Power::Unknown,
        }
    }

    pub fn outlet(self) -> Option<OutletCommand> {
        match self {
            Self::Outlet(outlet) => Some(outlet),
            _ => None,
        }
    }

    pub fn setting(self) -> Option<AudioSetting> {
        match self {
            Self::Audio(setting) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn unresolved(self, seen: &Readings<'_>, audio: Option<AudioSetting>) -> bool {
        match self {
            Self::SelectInput => seen.receiver.value != Power::On || !seen.input_matches(),
            Self::Audio(setting) => audio.is_none() || Some(setting) == audio,
            Self::Receiver { on } => seen.receiver.value != Power::from(on),
            Self::Tv { on } => seen.tv.value != Power::from(on),
            Self::Observe(Device::Audio) => audio.is_none(),
            Self::None | Self::Observe(_) | Self::Outlet(_) => false,
        }
    }
}

impl From<bool> for Power {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Task {
    pub outlet: OutletCommand,
    pub settle: u64,
}

impl Task {
    pub(super) fn command(self) -> Command {
        Command::Outlet(self.outlet)
    }
}

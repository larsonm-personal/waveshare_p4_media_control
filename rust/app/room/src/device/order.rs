//! An order is a single absolute request or an explicit key press.
//! Keep its original source until the worker reports the delivery status.
use crate::{Receipt, audio_key};
use avr_control::{Command as Avr, Compression};
use puck_dial::model::{Key, Scene};
use puck_policy::room::dispatch::Work;
use std::sync::Arc;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    None,
    Blocked,
    Sent,
    Confirmed,
    Unchanged,
    Uncertain,
    Read,
    Checked,
    Accepted,
    Refused,
}
impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Blocked => "blocked",
            Self::Sent => "sent",
            Self::Confirmed => "confirmed",
            Self::Unchanged => "unchanged",
            Self::Uncertain => "uncertain",
            Self::Read => "read",
            Self::Checked => "checked",
            Self::Accepted => "accepted",
            Self::Refused => "refused",
        }
    }
    pub fn scene(self, order: &Order) -> Receipt {
        match self {
            // The Denon driver reports a lost reply as Uncertain. Blocked
            // means the guard stopped the request before dispatch. Other
            // transports may also report permission errors as Blocked.
            Self::Blocked
                if matches!(
                    order,
                    Order::ReceiverPower(_) | Order::ReceiverInput(_) | Order::Audio(_)
                ) =>
            {
                Receipt::NotSent
            }
            Self::Sent | Self::Confirmed => Receipt::Sent,
            Self::Unchanged => Receipt::Unchanged,
            Self::Uncertain => Receipt::Uncertain,
            _ => Receipt::Refused,
        }
    }
}

#[derive(Default, Clone)]
pub struct Origin {
    pub label: String,
    pub player: Scene,
    pub key: Key,
    /// A display receipt only. Never used to authorize an equipment request.
    pub notice: u32,
}

/// Shared with a queued order. The emitter can be replaced before the
/// worker finishes, so no string borrows the editable settings document.
pub struct Emission {
    pub destination: Arc<str>,
    pub group: Arc<str>,
    pub command: Box<str>,
}

#[derive(Clone, Copy)]
pub struct PlayerCommand {
    pub key: &'static str,
    pub check_tv: bool,
}
#[derive(Clone)]
pub enum Order {
    Volume { db: f64, ceiling: f64 },
    Mute { muted: bool, ceiling: f64 },
    Read,
    ReceiverInput(String),
    ReceiverMenu(String),
    ReceiverPower(bool),
    Audio(Avr),
    Compression(Compression),
    TvPower(bool),
    TvInput(String),
    TvKey(String),
    ShieldKey(String),
    ShieldPlayer(PlayerCommand),
    DiscPlayer(PlayerCommand, Arc<Emission>),
    RokuPlayer(PlayerCommand, Arc<Emission>),
    Infrared(Arc<Emission>),
    Light(String),
    Outlet(String, bool),
    Check(String),
}
impl Order {
    pub fn kind(&self) -> Work {
        match self {
            Self::Volume { .. } => Work::Volume,
            Self::Mute { .. } => Work::Mute,
            Self::Read => Work::Read,
            Self::ReceiverInput(_) => Work::ReceiverInput,
            Self::ReceiverMenu(_) => Work::ReceiverMenu,
            Self::ReceiverPower(_) => Work::ReceiverPower,
            Self::Audio(_) => Work::Audio,
            Self::Compression(_) => Work::Compression,
            Self::TvPower(_) => Work::TvPower,
            Self::TvInput(_) => Work::TvInput,
            Self::TvKey(_) => Work::TvKey,
            Self::ShieldKey(_) => Work::ShieldKey,
            Self::ShieldPlayer(..) => Work::ShieldPlayer,
            Self::DiscPlayer(..) => Work::DiscPlayer,
            Self::RokuPlayer(..) => Work::RokuPlayer,
            Self::Infrared(_) => Work::Infrared,
            Self::Light(_) => Work::Light,
            Self::Outlet(..) => Work::Outlet,
            Self::Check(_) => Work::Check,
        }
    }
    pub fn device(&self) -> &'static str {
        use Work::*;
        match self.kind() {
            Volume | Mute | Read | ReceiverInput | ReceiverMenu | ReceiverPower | Audio
            | Compression => "denon",
            TvPower | TvInput | TvKey => "tv",
            ShieldKey | ShieldPlayer => "shield",
            DiscPlayer => "disc",
            RokuPlayer => "roku",
            Infrared | Light | Outlet | Check => "home_assistant",
        }
    }
    pub fn key(&self) -> &str {
        match self {
            Self::Volume { .. } => "volume",
            Self::Mute { .. } => "mute",
            Self::Read => "level_read",
            Self::ReceiverInput(_) | Self::TvInput(_) => "input",
            Self::ReceiverMenu(_) => "menu",
            Self::ReceiverPower(_) | Self::TvPower(_) => "power",
            Self::Audio(v) => audio_key(*v),
            Self::Compression(_) => "compression",
            Self::TvKey(s) | Self::ShieldKey(s) => s,
            Self::ShieldPlayer(cmd) | Self::DiscPlayer(cmd, _) | Self::RokuPlayer(cmd, _) => {
                cmd.key
            }
            Self::Infrared(_) => "infrared",
            Self::Light(_) => "activate_scene",
            Self::Outlet(..) => "switch",
            Self::Check(_) => "check",
        }
    }
    fn player(&self) -> Option<PlayerCommand> {
        match self {
            Self::ShieldPlayer(cmd) | Self::DiscPlayer(cmd, _) | Self::RokuPlayer(cmd, _) => {
                Some(*cmd)
            }
            _ => None,
        }
    }
    pub fn check_tv(&self) -> bool {
        self.player().is_some_and(|cmd| cmd.check_tv)
    }
    pub fn routed(&self) -> bool {
        self.player().is_some()
    }
}

use crate::{
    config::files::LocalEdit,
    prelude::*,
    room::{Receipt, audio_key, audio_value},
};
use avr_control::{Command as Avr, Compression};
use puck_policy::{
    dial::pairing,
    direct::{Answer, LightingResult, Reply},
    model::{Key, Scene},
    room::dispatch::Work,
};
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
    pub fn scene(self) -> Receipt {
        match self {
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
    pub show: bool,
}
/// A readback that found no change can refresh the dial without
/// authorizing a write or claiming that a button press was delivered.
#[derive(Default, Clone, Copy)]
pub struct ButtonResults {
    direct: Option<Reply<Outcome>>,
    pub(super) lighting: Option<Reply<LightingResult>>,
    pub retry: bool,
}

impl ButtonResults {
    pub fn record_direct(&mut self, operation: u64, status: Outcome) {
        self.direct = (status != Outcome::None).then_some(Reply::new(operation, status));
    }

    pub fn record_light(&mut self, operation: u64, status: Outcome) {
        let result = match status {
            Outcome::None => None,
            Outcome::Accepted => Some(LightingResult::Accepted),
            Outcome::Refused => Some(LightingResult::Refused),
            _ => Some(LightingResult::Uncertain),
        };
        self.lighting = result.map(|result| Reply::new(operation, result));
    }

    pub(crate) fn has_direct_result(&self) -> bool {
        self.direct.is_some()
    }

    pub(super) fn answer(&self) -> Option<Reply<Answer>> {
        let reply = self.direct?;
        let answer = match reply.result {
            Outcome::None | Outcome::Unchanged => return None,
            Outcome::Sent | Outcome::Confirmed => Answer::Sent,
            Outcome::Uncertain => Answer::Uncertain,
            Outcome::Checked => Answer::Checked,
            _ => Answer::Refused,
        };
        Some(Reply::new(reply.operation, answer))
    }
}

#[derive(Default, Clone)]
pub struct Receipts {
    pub player_key: Origin,
    pub handset_key: Origin,
    pub handset: String,
    pub buttons: ButtonResults,
    pub level: Outcome,
    pub player: Outcome,
}
impl Receipts {
    pub fn empty(&self) -> bool {
        self.level == Outcome::None
            && self.player == Outcome::None
            && !self.buttons.has_direct_result()
            && self.buttons.lighting.is_none()
            && self.handset.is_empty()
            && !self.buttons.retry
    }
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
    // Explicit public projection. IR destinations and learned codes are never serialized.
    pub fn describe(&self) -> Json {
        let mut out = json!({"device":self.device(),"key":self.key()});
        if self.routed() {
            out.set("routed", true);
        }
        if self.check_tv() {
            out.set("check_tv_input", true);
        }
        match self {
            Self::Volume { db, ceiling } => {
                out.set("db", *db);
                out.set("ceiling_db", *ceiling);
            }
            Self::Mute { muted, ceiling } => {
                out.set("muted", *muted);
                out.set("ceiling_db", *ceiling);
            }
            Self::ReceiverInput(s) | Self::TvInput(s) => out.set("input", s.as_str()),
            Self::ReceiverMenu(s) => out.set("value", s.as_str()),
            Self::ReceiverPower(on) | Self::TvPower(on) | Self::Outlet(_, on) => {
                out.set("value", if *on { "on" } else { "off" })
            }
            Self::Audio(v) => out.set("value", audio_value(*v)),
            Self::Compression(v) => out.set("value", audio_value(Avr::Compression(*v))),
            _ => {}
        }
        if let Self::Light(target) | Self::Outlet(target, _) | Self::Check(target) = self {
            out.set("target", target.as_str());
        }
        out
    }
}

#[derive(Default, Clone)]
pub struct PairChoice {
    pub effect: pairing::Effect,
    pub device: &'static str,
    pub id: String,
}
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Position {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}
impl Position {
    pub fn write(self) -> Json {
        json!({"scale":self.scale,"x":self.x,"y":self.y})
    }
}

#[derive(Default)]
pub struct Effects {
    pub action: Option<Order>,
    pub scene_action: Option<Order>,
    pub check: Option<u64>,
    pub origin: Origin,
    pub pair: PairChoice,
    pub handset: String,
    pub feedback: String,
    pub output: Vec<String>,
    pub restore: bool,
    pub stop_turns: bool,
    pub settings: Option<Box<LocalEdit>>,
    pub scene_sample: Option<Arc<super::SceneSample>>,
    pub scene_change: Option<super::SceneChange>,
    pub position: Option<Position>,
    pub disconnected: bool,
}
impl Effects {
    pub fn edit(&mut self) -> &mut LocalEdit {
        self.settings.get_or_insert_with(Box::default)
    }
    pub fn empty(&self) -> bool {
        self.pair.effect == pairing::Effect::None
            && self.action.is_none()
            && self.scene_action.is_none()
            && !self.restore
            && !self.stop_turns
            && self.check.is_none()
            && self.handset.is_empty()
            && self.feedback.is_empty()
            && self.output.is_empty()
            && self.settings.is_none()
            && self.scene_sample.is_none()
            && self.scene_change.is_none()
            && self.position.is_none()
            && !self.disconnected
    }
}

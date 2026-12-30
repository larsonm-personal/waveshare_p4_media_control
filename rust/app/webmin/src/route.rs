//! Parse the operation once. Setup actions form a separate type so a new
//! equipment edit can only enter the room through its permission check.
use crate::Answer;
use json_values::{Json, JsonExt, take_field};
use puck_policy::dial::browser::{REQUEST_LIMIT, Reject, Submission, submit};
use zeroize::Zeroizing;

const MAX_FORM: usize = 48 * 1024;

/// Large editor requests run on the HTTP task. All other requests can
/// cross the task boundary as owned commands.
pub enum Work {
    Buttons(Json),
    VolumeLimit(Json),
    Room(Command),
}

pub enum Command {
    Dial(Option<u64>),
    State,
    History,
    ButtonForm,
    MissingPage,
    Input(Result<Submission, Reject>),
    Logout,
    Pairing(bool),
    Post(Operation, Json),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Dial,
    RemoteView,
    RemotePosition,
    DenonRecording,
    Cast,
    Refresh,
    Watch,
    Poll,
    Inspect(Inspect),
    Setup(Setup),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inspect {
    SceneInputs,
    Picture,
    DenonAudio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    IrDestinations,
    IrCommands,
    RemoteSettings,
    Discover,
    Assistant(Account),
    Forget,
    CancelPairing,
    Denon,
    Tv,
    ShieldStart,
    Shield,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Account {
    Switches,
    CheckLinks,
    Assign,
    Forget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Post {
    Login,
    Logout,
    AllowPairing,
    Input,
    Buttons,
    VolumeLimit,
    Operation(Operation),
}

impl Post {
    pub fn named(name: &str) -> Self {
        let action = match name {
            "login" => return Self::Login,
            "logout" => return Self::Logout,
            "allow-pairing" => return Self::AllowPairing,
            "input" => return Self::Input,
            "buttons" => return Self::Buttons,
            "volume-limit" => return Self::VolumeLimit,
            "dial" => Operation::Dial,
            "remote-view" => Operation::RemoteView,
            "remote-position" => Operation::RemotePosition,
            "denon-recording" => Operation::DenonRecording,
            "cast" => Operation::Cast,
            "refresh" => Operation::Refresh,
            "watch" => Operation::Watch,
            "operation" => Operation::Poll,
            "scene-inputs" => Operation::Inspect(Inspect::SceneInputs),
            "picture" => Operation::Inspect(Inspect::Picture),
            "denon-audio" => Operation::Inspect(Inspect::DenonAudio),
            other => Operation::Setup(match other {
                "ir-destinations" => Setup::IrDestinations,
                "ir-commands" => Setup::IrCommands,
                "remote-settings" => Setup::RemoteSettings,
                "discover" => Setup::Discover,
                "switches" => Setup::Assistant(Account::Switches),
                "check-links" => Setup::Assistant(Account::CheckLinks),
                "assign" => Setup::Assistant(Account::Assign),
                "forget" => Setup::Forget,
                "cancel-pairing" => Setup::CancelPairing,
                "denon" => Setup::Denon,
                "tv" => Setup::Tv,
                "shield-start" => Setup::ShieldStart,
                "shield" => Setup::Shield,
                // The setup gate precedes a 404 even for an unknown edit.
                _ => Setup::Unknown,
            }),
        };
        Self::Operation(action)
    }

    /// Reject oversized bodies before the transport allocates a buffer.
    /// A rejected request cannot extend a session or withdraw a grant.
    pub fn receive(
        self,
        len: usize,
        content_type: &str,
        read: impl FnOnce(usize) -> Option<Zeroizing<Vec<u8>>>,
    ) -> Answer<Incoming<'static>> {
        let limit = if self == Self::Input {
            REQUEST_LIMIT
        } else {
            MAX_FORM
        };
        if !(1..=limit).contains(&len) || !content_type.starts_with("application/json") {
            return Err("Expected a JSON object.".into());
        }
        let bytes = read(limit)
            .filter(|b| b.len() == len)
            .ok_or("Incomplete request.")?;
        let form = || {
            Json::parse(&*bytes)
                .filter(Json::is_object)
                .ok_or("Invalid request.")
        };
        let signed = match self {
            Self::Login => {
                let password = take_field(&mut form()?, "password");
                return Ok(Incoming(Request::Login(password)));
            }
            Self::Logout => {
                form()?;
                Signed::Logout
            }
            Self::AllowPairing => {
                let mut data = form()?;
                Signed::Pairing {
                    allow: data["allow"].as_bool(),
                    password: take_field(&mut data, "password"),
                }
            }
            Self::Buttons => Signed::Dispatch(Work::Buttons(form()?)),
            Self::VolumeLimit => Signed::Dispatch(Work::VolumeLimit(form()?)),
            Self::Operation(action) => Signed::Dispatch(Work::Room(Command::Post(action, form()?))),
            Self::Input => {
                // A JSON tree would discard duplicate fields. Defer reporting
                // parser errors until the room has checked session ownership.
                std::str::from_utf8(&bytes).map_err(|_| "Invalid request.")?;
                return Ok(Incoming::room(Command::Input(submit(&bytes))));
            }
        };
        Ok(Incoming(Request::Signed(signed)))
    }
}

pub(super) enum Request<'a> {
    Ready,
    Login(Option<Zeroizing<String>>),
    Signed(Signed<'a>),
}

pub(super) enum Signed<'a> {
    Logout,
    Dial(&'a str),
    Pairing {
        allow: Option<bool>,
        password: Option<Zeroizing<String>>,
    },
    Dispatch(Work),
}

/// Only a parsed request can enter the session table. A dial tag need
/// only live until authorization. All work sent to the room is owned.
pub struct Incoming<'a>(pub(super) Request<'a>);

impl<'a> Incoming<'a> {
    pub fn get(action: &str, if_none_match: impl FnOnce() -> &'a str) -> Self {
        match action {
            "ready" => Self(Request::Ready),
            "dial" => Self(Request::Signed(Signed::Dial(if_none_match()))),
            "state" => Self::room(Command::State),
            "scene-history" => Self::room(Command::History),
            "buttons" => Self::room(Command::ButtonForm),
            _ => Self::room(Command::MissingPage),
        }
    }
    fn room(command: Command) -> Self {
        Self(Request::Signed(Signed::Dispatch(Work::Room(command))))
    }
}

//! Parse the operation once. Setup actions form a separate type so a new
//! equipment edit can only enter the room through its permission check.
use crate::Answer;
use json_values::{Json, JsonExt, take_field};
use puck_policy::dial::browser::{REQUEST_LIMIT, Reject, Submission, submit};
use zeroize::Zeroizing;

const MAX_FORM: usize = 48 * 1024;
/// Bound each binary request so a slow sender cannot monopolize the dashboard for a whole image.
pub const IMAGE_BLOCK: usize = 64 * 1024;

/// Large editor requests run on the HTTP task. All other requests can
/// cross the task boundary as owned commands.
pub enum Work {
    Buttons(Json),
    Configuration(Json),
    Firmware(Json),
    Guide(Json),
    Image {
        transfer: String,
        offset: usize,
        bytes: Zeroizing<Vec<u8>>,
    },
    VolumeLimit(Json),
    Room(Command),
}

pub enum Command {
    Dial(Option<u64>),
    State,
    History,
    Recovery,
    ScenePreview(usize),
    ButtonForm,
    MissingPage,
    Input(Result<Submission, Reject>),
    ShieldText {
        version: u32,
        revision: u32,
        text: Zeroizing<String>,
    },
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
    RouteRecording,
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
    IrLearning,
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
    ShieldText,
    Buttons,
    Configuration,
    Firmware,
    Guide,
    VolumeLimit,
    Operation(Operation),
}

// No general JSON tree or user text in errors. Keep both the decoded
// buffer and the one owned copy on the zeroizing request path.
fn shield_text(bytes: &[u8]) -> Answer<Command> {
    use puck_policy::dial::browser::version;
    const INVALID: &str = "Invalid keyboard request.";
    let mut data = Zeroizing::new([0u8; 256]);
    let mut slots = [[0; 4]; 7];
    let form = bounded_json::parse(
        bytes,
        &mut data[..],
        &mut slots,
        bounded_json::Options {
            comments: false,
            max_depth: 1,
        },
    )
    .map_err(|_| INVALID)?;
    let field = |name| form.get(name).and_then(|v| v.text()).ok_or(INVALID);
    let text = field("text")?;
    if form.count() != 3 || text.is_empty() || text.len() > 96 {
        return Err(INVALID.into());
    }
    Ok(Command::ShieldText {
        version: version(field("version")?).ok_or(INVALID)?,
        revision: version(field("revision")?).ok_or(INVALID)?,
        text: Zeroizing::new(text.to_owned()),
    })
}

impl Post {
    pub fn named(name: &str) -> Self {
        let action = match name {
            "login" => return Self::Login,
            "logout" => return Self::Logout,
            "allow-pairing" => return Self::AllowPairing,
            "input" => return Self::Input,
            "shield-text" => return Self::ShieldText,
            "buttons" => return Self::Buttons,
            "configuration" => return Self::Configuration,
            "firmware" => return Self::Firmware,
            "guide" => return Self::Guide,
            "volume-limit" => return Self::VolumeLimit,
            "dial" => Operation::Dial,
            "remote-view" => Operation::RemoteView,
            "remote-position" => Operation::RemotePosition,
            "denon-recording" => Operation::DenonRecording,
            "route-recording" => Operation::RouteRecording,
            "cast" => Operation::Cast,
            "refresh" => Operation::Refresh,
            "watch" => Operation::Watch,
            "operation" => Operation::Poll,
            "scene-inputs" => Operation::Inspect(Inspect::SceneInputs),
            "picture" => Operation::Inspect(Inspect::Picture),
            "denon-audio" => Operation::Inspect(Inspect::DenonAudio),
            other => Operation::Setup(match other {
                "ir-learning" => Setup::IrLearning,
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
        let limit = if matches!(self, Self::Input | Self::ShieldText) {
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
            Self::Configuration => Signed::Dispatch(Work::Configuration(form()?)),
            Self::Firmware => Signed::Dispatch(Work::Firmware(form()?)),
            Self::Guide => Signed::Dispatch(Work::Guide(form()?)),
            Self::VolumeLimit => Signed::Dispatch(Work::VolumeLimit(form()?)),
            Self::Operation(action) => Signed::Dispatch(Work::Room(Command::Post(action, form()?))),
            Self::ShieldText => return Ok(Incoming::room(shield_text(&bytes)?)),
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
    Image,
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
            "recovery" => Self::room(Command::Recovery),
            "scene-history" => Self::room(Command::History),
            _ if action.starts_with("scene-preview/") => {
                match action.as_bytes().strip_prefix(b"scene-preview/") {
                    Some([slot @ b'0'..=b'4']) => {
                        Self::room(Command::ScenePreview(usize::from(*slot - b'0')))
                    }
                    _ => Self::room(Command::MissingPage),
                }
            }
            "buttons" => Self::room(Command::ButtonForm),
            _ => Self::room(Command::MissingPage),
        }
    }
    /// Authenticate first. The server reads one bounded block only when
    /// a session authorizes it. An image is never a JSON request.
    pub fn image(len: usize, mime: &str) -> Answer<Self> {
        if !(1..=IMAGE_BLOCK).contains(&len) || mime != "application/octet-stream" {
            return Err("Expected a firmware block.".into());
        }
        Ok(Self(Request::Signed(Signed::Image)))
    }

    fn room(command: Command) -> Self {
        Self(Request::Signed(Signed::Dispatch(Work::Room(command))))
    }
}

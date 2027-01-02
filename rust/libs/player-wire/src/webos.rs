//! Paired webOS connections. The caller owns both WebSockets, the
//! credential store, timeouts and cancellation. A request is written once.
use super::Json;
use core::fmt::{self, Write};

const BUTTONS: &[(&str, &str)] = &[
    ("up", "UP"),
    ("down", "DOWN"),
    ("left", "LEFT"),
    ("right", "RIGHT"),
    ("select", "ENTER"),
    ("home", "HOME"),
    ("back", "BACK"),
    ("settings", "QMENU"),
    ("channel_up", "CHANNELUP"),
    ("channel_down", "CHANNELDOWN"),
    ("guide", "GUIDE"),
    ("home_hub", "INPUT_HUB"),
    ("netflix", "NETFLIX"),
    ("prime", "AMAZON"),
    ("more", "SCREEN_REMOTE"),
    ("tv_cc", "CC"),
    ("info", "INFO"),
    ("exit", "EXIT"),
    ("play", "PLAY"),
    ("pause", "PAUSE"),
    ("stop", "STOP"),
    ("rewind", "REWIND"),
    ("forward", "FASTFORWARD"),
    ("red", "RED"),
    ("green", "GREEN"),
    ("yellow", "YELLOW"),
    ("blue", "BLUE"),
];

const SUBSCRIPTIONS: &[(&str, &str, bool)] = &[
    (
        "pointer",
        "com.webos.service.networkinput/getPointerInputSocket",
        false,
    ),
    (
        "power",
        "com.webos.service.tvpower/power/getPowerState",
        true,
    ),
    (
        "foreground",
        "com.webos.applicationManager/getForegroundAppInfo",
        true,
    ),
    ("inputs", "tv/getExternalInputList", true),
    ("system", "system/getSystemInfo", false),
    (
        "sound",
        "com.webos.service.apiadapter/audio/getSoundOutput",
        true,
    ),
];

pub fn keys() -> impl Iterator<Item = &'static str> {
    BUTTONS.iter().map(|b| b.0).chain([
        "0",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "wheel_up",
        "wheel_down",
    ])
}

#[derive(Clone, Copy)]
pub enum Query {
    Hello,
    Register,
    Listen,
    Pointer,
    Switch,
    Preset,
    Picture,
    Press,
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn button(out: &mut impl Write, name: &str) -> fmt::Result {
    if matches!(name, "wheel_up" | "wheel_down") {
        let dy = if name == "wheel_up" { "-1" } else { "1" };
        return write!(out, "type:scroll\ndx:0\ndy:{dy}\n\n");
    }
    let wire = if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() {
        name
    } else {
        BUTTONS.iter().find(|b| b.0 == name).ok_or(fmt::Error)?.1
    };
    write!(out, "type:button\nname:{wire}\n\n")
}

fn picture(group: &str) -> &'static [&'static str] {
    match group {
        "motion" => &["truMotionMode", "truMotionJudder", "truMotionBlur"],
        "upscaling" => &["superResolution", "ai_Picture"],
        "brightness" => &[
            "backlight",
            "brightness",
            "peakBrightness",
            "energySaving",
            "ai_Brightness",
        ],
        _ => &[],
    }
}

#[derive(Default)]
pub struct Sent {
    pub more: bool,
    pub name: Option<&'static str>,
}

impl Query {
    /// The encoder must write one quoted and escaped JSON string. Index
    /// starts at zero. Advance only after a successful write with more set.
    pub fn write<W: Write>(
        self,
        out: &mut W,
        value: &str,
        serial: u32,
        index: usize,
        quote: impl Fn(&mut W, &str) -> fmt::Result,
    ) -> Result<Sent, fmt::Error> {
        let mut sent = Sent::default();
        match self {
            Self::Hello => {
                out.write_str(r#"{"id":"hello","payload":{"appName":"#)?;
                quote(out, value)?;
                out.write_str(r#","deviceModel":"#)?;
                quote(out, value)?;
                out.write_str(r#"},"type":"hello"}"#)?;
            }
            Self::Register => {
                out.write_str(r#"{"id":"register","payload":{"#)?;
                if !value.is_empty() {
                    out.write_str(r#""client-key":"#)?;
                    quote(out, value)?;
                    out.write_char(',')?;
                }
                out.write_str(concat!(
                    r#""forcePairing":false,"manifest":{"appVersion":"1.0","manifestVersion":1,"permissions":["#,
                    r#""CONTROL_AUDIO","CONTROL_INPUT_MEDIA_PLAYBACK","CONTROL_INPUT_TV","CONTROL_MOUSE_AND_KEYBOARD","#,
                    r#""READ_RUNNING_APPS","READ_INPUT_DEVICE_LIST","READ_POWER_STATE","READ_SETTINGS","READ_APP_STATUS","#,
                    r#""CONTROL_POWER"]},"pairingType":"PROMPT"},"type":"register"}"#))?;
            }
            Self::Listen | Self::Pointer => {
                let &(id, uri, sub) = SUBSCRIPTIONS.get(index).ok_or(fmt::Error)?;
                let kind = if sub { "subscribe" } else { "request" };
                write!(
                    out,
                    r#"{{"id":"{id}","payload":{{}},"type":"{kind}","uri":"ssap://{uri}"}}"#
                )?;
                sent.more = matches!(self, Self::Listen) && index + 1 < SUBSCRIPTIONS.len();
            }
            Self::Switch => {
                if !valid_id(value) {
                    return Err(fmt::Error);
                }
                write!(
                    out,
                    r#"{{"id":"switch{serial}","payload":{{"inputId":"{value}"}},"type":"request","uri":"ssap://tv/switchInput"}}"#
                )?;
            }
            Self::Preset | Self::Picture => {
                let entries = if matches!(self, Self::Preset) {
                    &["pictureMode"][..]
                } else {
                    picture(value)
                };
                let key = *entries.get(index).ok_or(fmt::Error)?;
                let category = if key.starts_with("ai_") {
                    "aiPicture"
                } else {
                    "picture"
                };
                write!(
                    out,
                    r#"{{"id":"settings{serial}.{key}","payload":{{"category":"{category}","keys":["{key}"]}},"type":"request","uri":"ssap://settings/getSystemSettings"}}"#
                )?;
                sent.more = index + 1 < entries.len();
                sent.name = Some(key);
            }
            Self::Press => button(out, value)?,
        }
        Ok(sent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Hello,
    Pair,
    Resume,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Ignore,
    Register,
    Registered,
    Rejected,
    Invalid,
}

impl Stage {
    /// Only a successful registration can hand a client key to its owner.
    /// A TV resuming a session may omit the key it already accepted.
    pub fn accept<'a>(self, packet: impl Json<'a>, save: impl FnOnce(&'a str)) -> Registration {
        use Registration::*;
        match packet.string("type") {
            Some("hello") if self == Self::Hello => Register,
            Some("registered") if self != Self::Hello => {
                let Some(body) = packet.get("payload") else {
                    return Ignore;
                };
                let key = body.string("client-key").unwrap_or("");
                if key.len() > 512 {
                    return Invalid;
                }
                save(key);
                Registered
            }
            Some("error") => Rejected,
            Some("response") if self == Self::Resume => Rejected,
            _ => Ignore,
        }
    }
}

pub struct Context<'a> {
    pub host: &'a str,
    pub app: &'a str,
    pub power: &'a str,
    pub collecting: &'a str,
}

pub struct Input<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub app: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    Power(&'a str),
    Foreground(&'a str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting<'a> {
    Text(&'a str),
    Boolean(bool),
    /// The original integral token, including its sign.
    Integer(&'a str),
    Missing,
}

impl<'a> Setting<'a> {
    fn read(value: Option<impl Json<'a>>) -> Self {
        let Some(value) = value else {
            return Self::Missing;
        };
        if let Some(text) = value.text().filter(|s| s.len() <= 48) {
            return Self::Text(text);
        }
        if let Some(enabled) = value.boolean() {
            return Self::Boolean(enabled);
        }
        if let Some(number) = value.number()
            && (number.parse::<i64>().is_ok() || number.parse::<u64>().is_ok())
        {
            return Self::Integer(number);
        }
        Self::Missing
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event<'a> {
    Invalid,
    Ignore,
    SwitchRefused(u32),
    Pointer(&'a str),
    Source {
        source: Source<'a>,
        on: Option<bool>,
        changed: bool,
    },
    System(&'a str),
    Sound(&'a str),
    Inputs,
    Setting {
        key: &'a str,
        value: Setting<'a>,
    },
}

fn powered(power: &str, app: &str) -> Option<bool> {
    if power.is_empty() {
        return (!app.is_empty()).then_some(true);
    }
    Some(
        !["Power Off", "Standby", "Suspend"]
            .iter()
            .any(|p| power.contains(p)),
    )
}

fn pointer<'a>(host: &str, url: &'a str) -> Option<&'a str> {
    if url.len() > 1024 || url.bytes().any(|b| b <= b' ' || b == 127) {
        return None;
    }
    url.strip_prefix("wss://")?
        .strip_prefix(host)?
        .strip_prefix(":3001")
        .filter(|path| path.starts_with('/'))
}

impl Context<'_> {
    /// Live messages cannot change registration state. Returned fields
    /// borrow the packet and the caller receives each valid input once.
    pub fn accept<'a>(&self, packet: impl Json<'a>, mut port: impl FnMut(Input<'a>)) -> Event<'a> {
        if !packet.object() {
            return Event::Invalid;
        }
        let id = packet.string("id").unwrap_or("");
        let payload = packet.get("payload").filter(|v| v.object());
        if let Some(number) = id.strip_prefix("switch") {
            // An SSAP error can omit the payload. A positive reply only
            // acknowledges the request; the foreground proves the route.
            let refused = match packet.string("type") {
                Some("error") => true,
                Some("response") => {
                    payload
                        .and_then(|v| v.get("returnValue"))
                        .and_then(|v| v.boolean())
                        == Some(false)
                }
                _ => false,
            };
            if refused
                && (number == "0" || !number.starts_with(['0', '+']))
                && let Ok(serial) = number.parse::<u32>()
            {
                return Event::SwitchRefused(serial);
            }
            return Event::Ignore;
        }
        let Some(data) = payload else {
            return Event::Ignore;
        };
        let field = |name: &str| data.string(name).unwrap_or("");
        match id {
            "pointer" => {
                pointer(self.host, field("socketPath")).map_or(Event::Ignore, Event::Pointer)
            }
            "power" => {
                let state = field("state");
                Event::Source {
                    source: Source::Power(state),
                    on: powered(state, self.app),
                    changed: state != self.power,
                }
            }
            "foreground" => {
                let app = field("appId");
                Event::Source {
                    source: Source::Foreground(app),
                    on: powered(self.power, app),
                    changed: app != self.app,
                }
            }
            "system" => Event::System(field("modelName")),
            "sound" => Event::Sound(field("soundOutput")),
            "inputs" => {
                let Some(devices) = data.get("devices").filter(|v| v.array()) else {
                    return Event::Ignore;
                };
                for item in devices.items() {
                    let Some(id) = item.string("id").filter(|n| valid_id(n)) else {
                        continue;
                    };
                    port(Input {
                        id,
                        label: item.string("label").filter(|l| !l.is_empty()).unwrap_or(id),
                        app: item.string("appId").unwrap_or(""),
                    });
                }
                Event::Inputs
            }
            _ if !self.collecting.is_empty() => {
                let Some(key) = id.strip_prefix(self.collecting) else {
                    return Event::Ignore;
                };
                let value = Setting::read(data.get("settings").and_then(|v| v.get(key)));
                Event::Setting { key, value }
            }
            _ => Event::Ignore,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_is_local_to_paired_host_and_port() {
        assert_eq!(pointer("tv", "wss://tv:3001/fixture"), Some("/fixture"));
        for url in [
            "wss://tv.example:3001/input",
            "ws://tv:3001/input",
            "wss://tv:30010/input",
            "wss://tv:3001/ x",
            "wss://tv:3001/input\r\n",
        ] {
            assert_eq!(pointer("tv", url), None);
        }
    }

    #[test]
    fn power_preserves_unknown_and_screen_off_is_connected() {
        assert_eq!(powered("", ""), None);
        assert_eq!(powered("", "app"), Some(true));
        assert_eq!(powered("Screen Off", "app"), Some(true));
        assert_eq!(powered("Active Standby", "app"), Some(false));
    }
}

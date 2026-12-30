//! Paired webOS connections. Native code owns both WebSockets, the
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
        "motion" => &[
            "pictureMode",
            "truMotionMode",
            "truMotionJudder",
            "truMotionBlur",
        ],
        "upscaling" => &["pictureMode", "superResolution", "ai_Picture"],
        "brightness" => &[
            "pictureMode",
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
            Self::Picture => {
                let entries = picture(value);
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
    Live,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Invalid,
    Ignore,
    Register,
    Registered,
    Rejected,
    Pointer,
    Power,
    Foreground,
    System,
    Sound,
    Inputs,
    Text,
    Boolean,
    Integer,
    Missing,
}

pub struct Context<'a> {
    pub stage: Stage,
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

pub struct Reply<'a> {
    pub event: Event,
    pub key: &'a str,
    pub value: &'a str,
    pub on: Option<bool>,
    pub changed: bool,
    pub enabled: bool,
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
    pub fn accept<'a>(&self, packet: impl Json<'a>, mut port: impl FnMut(Input<'a>)) -> Reply<'a> {
        use Event::*;
        let mut reply = Reply {
            event: Ignore,
            key: "",
            value: "",
            on: None,
            changed: false,
            enabled: false,
        };
        let body = packet.get("payload");
        if self.stage != Stage::Live {
            let sent = self.stage != Stage::Hello;
            reply.event = match packet.string("type") {
                Some("hello") if !sent => Register,
                Some("registered") if sent && body.is_some() => {
                    reply.value = body.and_then(|b| b.string("client-key")).unwrap_or("");
                    if reply.value.len() > 512 {
                        Invalid
                    } else {
                        Registered
                    }
                }
                Some("error") => Rejected,
                Some("response") if self.stage == Stage::Resume => Rejected,
                _ => Ignore,
            };
            return reply;
        }
        if !packet.object() {
            reply.event = Invalid;
            return reply;
        }
        let Some(data) = body.filter(|v| v.object()) else {
            return reply;
        };
        let id = packet.string("id").unwrap_or("");
        let field = |name: &str| data.string(name).unwrap_or("");
        reply.event = match id {
            "pointer" => {
                let Some(path) = pointer(self.host, field("socketPath")) else {
                    return reply;
                };
                reply.value = path;
                Pointer
            }
            "power" => {
                reply.value = field("state");
                reply.changed = reply.value != self.power;
                reply.on = powered(reply.value, self.app);
                Power
            }
            "foreground" => {
                reply.value = field("appId");
                reply.changed = reply.value != self.app;
                reply.on = powered(self.power, reply.value);
                Foreground
            }
            "system" => {
                reply.value = field("modelName");
                System
            }
            "sound" => {
                reply.value = field("soundOutput");
                Sound
            }
            "inputs" => {
                let Some(devices) = data.get("devices").filter(|v| v.array()) else {
                    return reply;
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
                Inputs
            }
            _ if !self.collecting.is_empty() && id.starts_with(self.collecting) => {
                reply.key = &id[self.collecting.len()..];
                let setting = data.get("settings").and_then(|v| v.get(reply.key));
                if let Some(value) = setting.and_then(|v| v.text()).filter(|s| s.len() <= 48) {
                    reply.value = value;
                    Text
                } else if let Some(value) = setting.and_then(|v| v.boolean()) {
                    reply.enabled = value;
                    Boolean
                } else if let Some(value) = setting
                    .and_then(|v| v.number())
                    .filter(|s| s.parse::<i64>().is_ok() || s.parse::<u64>().is_ok())
                {
                    reply.value = value;
                    Integer
                } else {
                    Missing
                }
            }
            _ => Ignore,
        };
        reply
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

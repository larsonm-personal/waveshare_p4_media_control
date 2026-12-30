//! Editable protocol declarations. A catalog reference only describes a
//! physical key. The caller keeps learned commands and emitter identity private.
use super::{Action, Device, ResultDoc, Value, Writer, bindings};

impl Writer<'_> {
    fn catalog_profile(&mut self, ir: Value<'_>) -> ResultDoc {
        let path = self.remote_text(ir, "profile")?;
        if path.split('/').count() != 3 || path.contains(['\\', ':']) {
            return Err(self.invalid(format_args!("Expected an IR category/brand/profile")));
        }
        if path
            .split('/')
            .any(|s| matches!(s, "" | "." | "..") || s.trim_matches(' ') != s)
        {
            return Err(self.invalid(format_args!("Invalid IR profile component")));
        }
        Ok(())
    }

    pub(super) fn protocols(&mut self, root: Value<'_>, family: Device) -> ResultDoc {
        if let Some(ip) = root.get("ip") {
            self.remote_fields(ip, &["protocol"])?;
            let name = self.remote_text(ip, "protocol")?;
            if !matches!(
                (family, name),
                (Device::Tv, "lg_webos")
                    | (Device::Receiver, "denon_avr")
                    | (Device::Shield, "android_tv")
            ) {
                return Err(self.invalid(format_args!("Wrong IP protocol for handset")));
            }
        }
        if let Some(ir) = root.get("ir") {
            self.remote_fields(ir, &["database", "revision", "profile"])?;
            let revision = self.remote_text(ir, "revision")?;
            if self.remote_text(ir, "database")? != "OpenInfrared"
                || !super::packed::lower_hex(revision, 40)
            {
                return Err(self.invalid(format_args!("Expected a pinned OpenInfrared revision")));
            }
            self.catalog_profile(ir)?;
        }
        Ok(())
    }

    fn ip_command<'a>(&mut self, family: Device, command: &'a str) -> ResultDoc<(Action, &'a str)> {
        let key = match (family, command) {
            (Device::Tv, s) if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => s,
            (Device::Receiver, s) if s.starts_with("SI") => {
                return Ok((Action::ReceiverInput, &s[2..]));
            }
            (Device::Tv, "UP") => "up",
            (Device::Tv, "DOWN") => "down",
            (Device::Tv, "LEFT") => "left",
            (Device::Tv, "RIGHT") => "right",
            (Device::Tv, "ENTER") => "select",
            (Device::Tv, "HOME") => "home",
            (Device::Tv, "BACK") => "back",
            (Device::Tv, "QMENU") => "settings",
            (Device::Tv, "CHANNELUP") => "channel_up",
            (Device::Tv, "CHANNELDOWN") => "channel_down",
            (Device::Tv, "GUIDE") => "guide",
            (Device::Tv, "INPUT_HUB") => "home_hub",
            (Device::Tv, "NETFLIX") => "netflix",
            (Device::Tv, "AMAZON") => "prime",
            (Device::Tv, "SCREEN_REMOTE") => "more",
            (Device::Tv, "CC") => "tv_cc",
            (Device::Tv, "INFO") => "info",
            (Device::Tv, "EXIT") => "exit",
            (Device::Tv, "PLAY") => "play",
            (Device::Tv, "PAUSE") => "pause",
            (Device::Tv, "STOP") => "stop",
            (Device::Tv, "REWIND") => "rewind",
            (Device::Tv, "FASTFORWARD") => "forward",
            (Device::Tv, "RED") => "red",
            (Device::Tv, "GREEN") => "green",
            (Device::Tv, "YELLOW") => "yellow",
            (Device::Tv, "BLUE") => "blue",
            (Device::Shield, "DPAD_UP") => "up",
            (Device::Shield, "DPAD_DOWN") => "down",
            (Device::Shield, "DPAD_LEFT") => "left",
            (Device::Shield, "DPAD_RIGHT") => "right",
            (Device::Shield, "DPAD_CENTER") => "select",
            (Device::Shield, "BACK") => "back",
            (Device::Shield, "HOME") => "home",
            (Device::Shield, "SETTINGS") => "settings",
            (Device::Shield, "MENU") => "app_menu",
            (Device::Shield, "CAPTIONS") => "captions_toggle",
            (Device::Shield, "MEDIA_PLAY_PAUSE") => "toggle",
            (Device::Shield, "MEDIA_FAST_FORWARD") => "forward",
            (Device::Shield, "MEDIA_REWIND") => "rewind",
            (Device::Shield, "MEDIA_PLAY") => "play",
            (Device::Shield, "MEDIA_PAUSE") => "pause",
            (Device::Shield, "MEDIA_PREVIOUS") => "previous",
            (Device::Shield, "MEDIA_NEXT") => "next",
            (Device::Receiver, "MNCUP") => "up",
            (Device::Receiver, "MNCDN") => "down",
            (Device::Receiver, "MNCLT") => "left",
            (Device::Receiver, "MNCRT") => "right",
            (Device::Receiver, "MNENT") => "select",
            (Device::Receiver, "MNRTN") => "back",
            (Device::Receiver, "MNOPT") => "option",
            (Device::Receiver, "MNINF") => "info",
            (Device::Receiver, "MNMEN ON") => "setup_open",
            (Device::Receiver, "MNMEN OFF") => "setup_close",
            _ => return Err(self.invalid(format_args!("Unknown IP button command: {command}"))),
        };
        Ok((Action::Key, key))
    }

    pub(super) fn source_key<'a>(
        &mut self,
        root: Value<'_>,
        key: Value<'a>,
        family: Device,
        id: &str,
    ) -> ResultDoc<(Action, &'a str, u32)> {
        let tags = match key.get("tags") {
            Some(list) => self.tag_mask(Some(list))?,
            None => 0,
        };
        let (action, value) = if let Some(ip) = key.get("ip") {
            if root.get("ip").is_none()
                || key.get("action").is_some()
                || key.get("unavailable").is_some()
            {
                return Err(self.invalid(format_args!(
                    "Expected one IP binding and a handset protocol for {id}"
                )));
            }
            self.remote_fields(ip, &["command"])?;
            let command = self.remote_text(ip, "command")?;
            let (kind, value) = self.ip_command(family, command)?;
            if !bindings::valid_action(family, kind, value) {
                return Err(self.invalid(format_args!("Invalid handset command for {id}")));
            }
            (kind, value)
        } else {
            self.assignment(key, family, id)?
        };
        if let Some(ir) = key.get("ir") {
            if root.get("ir").is_none() {
                return Err(self.invalid(format_args!("Missing IR catalog for {id}")));
            }
            self.remote_fields(ir, &["button", "profile", "uncertainty"])?;
            self.remote_text(ir, "button")?;
            if ir.get("profile").is_some() {
                self.catalog_profile(ir)?;
            }
            if ir.get("uncertainty").is_some() {
                self.remote_text(ir, "uncertainty")?;
            }
        }
        Ok((action, value, tags))
    }
}

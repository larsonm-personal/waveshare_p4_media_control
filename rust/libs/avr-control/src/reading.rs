use crate::{Command, Compression, DynamicVolume, Input, Power};

#[derive(Clone, Copy, Debug)]
pub struct Zone<'a> {
    pub power: Power,
    pub input: &'a str,
    pub volume_db: Option<f64>,
    pub muted: Option<bool>,
    pub mode: &'a str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signal<'a> {
    pub codec: &'a str,
    pub compression: Option<Compression>,
    pub dynamic_volume: Option<DynamicVolume>,
    pub loudness: Option<bool>,
    pub dynamic_eq: Option<bool>,
}

#[derive(Clone, Copy, Debug)]
pub struct Reading<'a> {
    pub zone: Zone<'a>,
    pub signal: Option<Signal<'a>>,
}

/// The receiver can report a different unit in dispvalue. Use volume only.
pub fn decibels(s: &str) -> Option<f64> {
    let negative = s.starts_with('-');
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (digits, half) = match digits.split_once('.') {
        Some((digits, "5")) => (digits, true),
        Some((digits, "0")) => (digits, false),
        None => (digits, false),
        _ => return None,
    };
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let value = f64::from(digits.parse::<u8>().ok()?) + if half { 0.5 } else { 0.0 };
    let db = if negative { -value } else { value };
    (-80.0..=18.0).contains(&db).then_some(db)
}

impl<'a> Zone<'a> {
    pub fn parse(power: &str, input: &'a str, db: &str, mute: &str, mode: &'a str) -> Option<Self> {
        Some(Self {
            power: match power {
                "ON" => Power::On,
                "OFF" | "STANDBY" => Power::Standby,
                _ => return None,
            },
            input,
            volume_db: decibels(db),
            muted: match mute {
                "ON" | "on" => Some(true),
                "OFF" | "off" => Some(false),
                _ => None,
            },
            mode,
        })
    }

    pub fn can_read_signal(self) -> bool {
        self.power == Power::On && !self.input.is_empty()
    }

    pub fn same_signal_source(self, other: Self) -> bool {
        self.can_read_signal()
            && other.can_read_signal()
            && self.input == other.input
            && self.mode == other.mode
    }

    /// Compare a fresh read with the zone that authorized the pending write.
    /// Standby receivers can omit the source, mode and level. Only a wake may
    /// proceed on power alone. A shutdown must respect local control changes.
    pub fn allows_write(self, expected: Self, command: Command) -> bool {
        match command {
            Command::Power(Power::On) => {
                self.power == Power::Standby && expected.power == Power::Standby
            }
            Command::Input(target) if Input::from_source(self.input) == Some(target) => false,
            _ => self.same_control_state(expected),
        }
    }

    pub fn same_control_state(self, other: Self) -> bool {
        self.same_signal_source(other)
            && other.volume_db.is_some()
            && other.muted.is_some()
            && self.volume_db == other.volume_db
            && self.muted == other.muted
    }
}

fn normalized(text: &str) -> impl Iterator<Item = u8> + Clone + '_ {
    text.bytes()
        .filter(|b| b.is_ascii_alphanumeric() || *b == b'+')
        .map(|b| b.to_ascii_uppercase())
}

fn contains(mut text: impl Iterator<Item = u8> + Clone, fragment: &[u8]) -> bool {
    while let Some(c) = text.next() {
        if c == fragment[0]
            && text
                .clone()
                .take(fragment.len() - 1)
                .eq(fragment[1..].iter().copied())
        {
            return true;
        }
    }
    false
}

impl Reading<'_> {
    /// A new codec or a manual audio change invalidates the user's snapshot.
    /// Compare the controls, not telemetry such as sample rate or HDMI timing.
    /// An already satisfied request needs no write.
    pub fn allows_audio_write(self, expected: Option<Signal<'_>>, command: Command) -> bool {
        command.needs_signal()
            && self.signal.is_some()
            && self.signal == expected
            && self.matches(command) == Some(false)
    }

    /// A retained DRC value on a different soundtrack cannot confirm a command.
    pub fn compression_block(self, level: Option<Compression>) -> Option<&'static str> {
        if self.zone.power != Power::On {
            return Some("Standby");
        }
        let Some(s) = self.signal else {
            return Some("No data");
        };
        let codec = normalized(s.codec);
        let mode = normalized(self.zone.mode);
        if !self.zone.can_read_signal()
            || codec.clone().next().is_none()
            || mode.clone().next().is_none()
        {
            return Some("No data");
        }
        if contains(codec.clone(), b"PCM") {
            return Some("PCM");
        }
        if !mode.clone().eq("AUTO".bytes())
            && !mode.clone().eq("STEREO".bytes())
            && !contains(mode.clone(), b"DOLBY")
            && !contains(mode, b"DTS")
        {
            return Some("Mode");
        }
        let starts = |prefix: &str| codec.clone().take(prefix.len()).eq(prefix.bytes());
        if starts("DTS") {
            if s.compression.is_some() && level == Some(Compression::Automatic) {
                return Some("No Auto");
            }
        } else {
            if !["DOLBYD", "DOLBYD+", "DD", "DD+"]
                .iter()
                .any(|s| codec.clone().eq(s.bytes()))
                && !["DOLBYDIGITAL", "DOLBYATMOS", "DOLBYTRUEHD", "TRUEHD"]
                    .into_iter()
                    .any(starts)
            {
                return Some("Format");
            }
            match s.loudness {
                None => return Some("No LM"),
                Some(false) => return Some("LM off"),
                Some(true) => (),
            }
        }
        s.compression.is_none().then_some("No DRC")
    }

    pub fn matches(self, command: Command) -> Option<bool> {
        let z = self.zone;
        Some(match command {
            Command::Power(p) => z.power == p,
            _ if z.power != Power::On => return None,
            Command::SetVolume(db) => z.volume_db? == db,
            Command::SetMute(mute) => z.muted? == mute,
            Command::Input(input) if !z.input.is_empty() => {
                Input::from_source(z.input) == Some(input)
            }
            Command::SoundMode(mode) if !z.mode.is_empty() => {
                z.mode.eq_ignore_ascii_case(mode.label())
            }
            Command::Compression(c) if self.compression_block(Some(c)).is_none() => {
                self.signal?.compression? == c
            }
            Command::DynamicVolume(v) => self.signal?.dynamic_volume? == v,
            Command::SetLoudness(on) => self.signal?.loudness? == on,
            Command::SetDynamicEq(on) => self.signal?.dynamic_eq? == on,
            _ => return None,
        })
    }
}

/// Only explicit suffixes identify a range. Resolution alone says nothing about HDR.
pub fn split_range(text: &str) -> (&str, &str) {
    for tag in ["Dolby Vision", "HDR10+", "HDR10", "HLG", "HDR", "SDR"] {
        if let Some(signal) = text.strip_suffix(tag) {
            if signal.is_empty() || signal.ends_with([' ', ':']) {
                return (signal.trim_end_matches([' ', ':', '/']), tag);
            }
        }
    }
    (text, "")
}

/// Zero means explicitly unassigned. Missing or malformed choices are unknown.
pub fn hdmi_port(label: &str) -> Option<u8> {
    if label == "-" {
        return Some(0);
    }
    if !label.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    label.parse::<u8>().ok().filter(|p| (1..=99).contains(p))
}

pub fn parameter(code: &str, last: u8) -> Option<u8> {
    match code.as_bytes() {
        [n @ b'0'..=b'9'] if *n - b'0' <= last => Some(*n - b'0'),
        _ => None,
    }
}

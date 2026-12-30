// Option order is shared with diagnostics. A setting accepts a logical
// label. Only the input reader also accepts factory SI codes.
macro_rules! options {
    ($kind:ident { $($id:ident => ($label:literal, $code:literal)),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $kind { $($id),+ }
        impl $kind {
            pub const ALL: &'static [Self] = &[$(Self::$id),+];

            pub fn from_index(index: u8) -> Option<Self> {
                Self::ALL.get(usize::from(index)).copied()
            }

            pub const fn label(self) -> &'static str {
                match self { $(Self::$id => $label),+ }
            }

            pub const fn code(self) -> &'static str {
                match self { $(Self::$id => $code),+ }
            }

            pub fn named(value: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|entry| entry.label().eq_ignore_ascii_case(value))
            }
        }
    };
}

options!(Input {
    BluRay => ("Blu-ray", "BD"),
    MediaPlayer => ("Media Player", "MPLAY"),
    CableSat => ("CBL/SAT", "SAT/CBL"),
    Bluetooth => ("Bluetooth", "BT"),
    TvAudio => ("TV Audio", "TV"),
    Network => ("Network", "NET"),
    Game => ("Game", "GAME"),
    Aux1 => ("AUX1", "AUX1"),
    Aux2 => ("AUX2", "AUX2"),
    Cd => ("CD", "CD"),
    Phono => ("Phono", "PHONO"),
    Tuner => ("Tuner", "TUNER"),
});

options!(SoundMode {
    Automatic => ("Auto", "AUTO"),
    Stereo => ("Stereo", "STEREO"),
    Direct => ("Direct", "DIRECT"),
    PureDirect => ("Pure Direct", "PURE%20DIRECT"),
});

options!(Compression {
    Off => ("Off", "OFF"),
    Low => ("Low", "LOW"),
    Medium => ("Medium", "MID"),
    High => ("High", "HI"),
    Automatic => ("Auto", "AUTO"),
});

options!(DynamicVolume {
    Off => ("Off", "OFF"),
    Light => ("Light", "LIT"),
    Medium => ("Medium", "MED"),
    Heavy => ("Heavy", "HEV"),
});

// Setup has discrete commands. Never infer a toggle from the last key pressed.
options!(MenuKey {
    Up => ("up", "CUP"),
    Down => ("down", "CDN"),
    Left => ("left", "CLT"),
    Right => ("right", "CRT"),
    Enter => ("select", "ENT"),
    Back => ("back", "RTN"),
    Option => ("option", "OPT"),
    Info => ("info", "INF"),
    OpenSetup => ("setup_open", "MEN%20ON"),
    CloseSetup => ("setup_close", "MEN%20OFF"),
});

impl Input {
    pub fn from_source(source: &str) -> Option<Self> {
        if source.eq_ignore_ascii_case("GAME1") {
            return Some(Self::Game);
        }
        if source.eq_ignore_ascii_case("SAT&CBL") {
            return Some(Self::CableSat);
        }
        Self::named(source).or_else(|| {
            Self::ALL
                .iter()
                .copied()
                .find(|i| source.eq_ignore_ascii_case(i.code()))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]

pub enum Power {
    Standby,
    On,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Power(Power),
    Input(Input),
    SoundMode(SoundMode),
    Compression(Compression),
    DynamicVolume(DynamicVolume),
    SetVolume(f64),
    SetMute(bool),
    SetLoudness(bool),
    SetDynamicEq(bool),
    MenuKey(MenuKey),
}

fn switch(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("on") {
        Some(true)
    } else if value.eq_ignore_ascii_case("off") {
        Some(false)
    } else {
        None
    }
}

impl Command {
    pub fn setting(key: &str, value: &str) -> Option<Self> {
        Some(match key {
            "input" => Self::Input(Input::from_source(value)?),
            "mode" => Self::SoundMode(SoundMode::named(value)?),
            "compression" => Self::Compression(Compression::named(value)?),
            "dynamic-volume" => Self::DynamicVolume(DynamicVolume::named(value)?),
            "loudness" => Self::SetLoudness(switch(value)?),
            "dynamic-eq" => Self::SetDynamicEq(switch(value)?),
            _ => return None,
        })
    }

    pub fn needs_signal(self) -> bool {
        matches!(
            self,
            Self::Compression(_)
                | Self::DynamicVolume(_)
                | Self::SetLoudness(_)
                | Self::SetDynamicEq(_)
        )
    }

    /// Return a complete path in caller storage. No user-supplied string is interpolated.
    pub fn path(self, out: &mut [u8]) -> Option<&str> {
        const BASE: &str = "/goform/formiPhoneApp";
        let mut number = [0u8; 5];
        let direct = |prefix, code| ("Direct.xml?", prefix, code);
        let (action, prefix, code) = match self {
            Self::Power(mode) => (
                "Power.xml?1+Power",
                "",
                if mode == Power::On { "On" } else { "Standby" },
            ),
            Self::SetMute(on) => ("Mute.xml?1+Mute", "", if on { "On" } else { "Off" }),
            Self::SetVolume(db) => ("Volume.xml?1+", "", volume_code(db, &mut number)?),
            Self::MenuKey(k) => direct("MN", k.code()),
            Self::Input(i) => direct("SI", i.code()),
            Self::SoundMode(m) => direct("MS", m.code()),
            Self::Compression(c) => direct("PSDRC%20", c.code()),
            Self::DynamicVolume(v) => direct("PSDYNVOL%20", v.code()),
            Self::SetLoudness(on) => direct("PSLOM%20", if on { "ON" } else { "OFF" }),
            Self::SetDynamicEq(on) => direct("PSDYNEQ%20", if on { "ON" } else { "OFF" }),
        };
        let size = BASE.len() + action.len() + prefix.len() + code.len();
        let path = out.get_mut(..size)?;
        let mut pos = 0;
        for part in [BASE, action, prefix, code] {
            path[pos..pos + part.len()].copy_from_slice(part.as_bytes());
            pos += part.len();
        }
        core::str::from_utf8(path).ok()
    }
}

fn volume_code(db: f64, out: &mut [u8; 5]) -> Option<&str> {
    if !(-80.0..=18.0).contains(&db) {
        return None;
    }
    let halves = (db * 2.0) as i16;
    if db != f64::from(halves) * 0.5 {
        return None;
    }
    let abs = halves.unsigned_abs() as u8;
    let whole = abs / 2;
    out[4] = if abs & 1 != 0 { b'5' } else { b'0' };
    out[3] = b'.';
    out[2] = b'0' + whole % 10;
    let mut start = 2;
    if whole >= 10 {
        start -= 1;
        out[start] = b'0' + whole / 10;
    }
    if halves < 0 {
        start -= 1;
        out[start] = b'-';
    }
    core::str::from_utf8(&out[start..]).ok()
}

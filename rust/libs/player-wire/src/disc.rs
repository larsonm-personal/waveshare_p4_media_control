//! Read-only Panasonic playback. The playback query and the optional
//! title query belong to one poll. Do not join data across polls.
use core::str;

pub const PATH: &str = "/WAN/dvdr/dvdr_ctrl.cgi";
pub const PLAYBACK: &str = "cCMD_PST.x=100&cCMD_PST.y=100";
pub const TITLE: &str = "cCMD_GET_STATUS.x=100&cCMD_GET_STATUS.y=100";
pub const MAX_REPLY: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Playing,
    Paused,
    Stopped,
    Standby,
    Unknown,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Playing => "PLAYING",
            Self::Paused => "PAUSED",
            Self::Stopped => "STOPPED",
            Self::Standby => "STANDBY",
            Self::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub state: State,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Limited,
    Title {
        standby: bool,
        duration_ms: Option<u64>,
    },
}

// Accept a single successful record. Reject partial lines, missing
// columns, overflow and error replies instead of manufacturing zeroes.
fn record<const N: usize>(bytes: &[u8]) -> Option<[i32; N]> {
    if bytes.len() > MAX_REPLY {
        return None;
    }
    let row = str::from_utf8(bytes)
        .ok()?
        .strip_prefix("00,\"\",1\r\n")?
        .strip_suffix("\r\n")?;
    let mut fields = row.split(',');
    let mut values = [0; N];
    for v in &mut values {
        *v = fields.next()?.parse().ok()?;
    }
    fields.next().is_none().then_some(values)
}

fn millis(seconds: i32) -> Option<u64> {
    Some(u64::try_from(seconds).ok()? * 1000)
}

impl Detail {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        // A refusal of the optional query is an elapsed-only player.
        // A failure of the playback query never selects this mode.
        if bytes == b"FE\r\n" {
            return Some(Self::Limited);
        }
        let [power, _, _, _, seconds] = record(bytes)?;
        Some(Self::Title {
            standby: power == 0,
            duration_ms: millis(seconds).filter(|&ms| ms > 0),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Playback {
    code: i32,
    position: i32,
}

impl Playback {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let [code, position, _, _] = record(bytes)?;
        Some(Self { code, position })
    }

    pub fn reading(self, detail: Detail) -> Reading {
        let state = match self.code {
            1 => State::Playing,
            2 => State::Paused,
            0 if matches!(detail, Detail::Title { standby: true, .. }) => State::Standby,
            0 => State::Stopped,
            _ => State::Unknown,
        };
        let mut reading = Reading {
            state,
            position_ms: None,
            duration_ms: None,
        };
        if matches!(state, State::Playing | State::Paused) {
            reading.position_ms = millis(self.position);
            if let Detail::Title { duration_ms, .. } = detail {
                reading.duration_ms =
                    duration_ms.filter(|&ms| reading.position_ms.is_none_or(|pos| pos <= ms));
            }
        }
        reading
    }
}

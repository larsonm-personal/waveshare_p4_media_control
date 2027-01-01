//! Read-only HEOS discovery and progress. Only accept a single player
//! matching the requested address. Discard all titles and library data.
use super::{Error, Json, Result, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Ignore,
    Report,
    Discover,
    Subscribe,
    Refresh,
    AwaitMedia,
    Registered,
    State,
    Position,
    Status,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Discovering,
    Unmatched,
    Unknown,
    Playing,
    Paused,
    Stopped,
}

// A media reply names a player but has no track revision. Allow at most
// one outstanding query and drain its reply before requesting a new one.
#[derive(Default, Clone, Copy)]
enum MediaRequest {
    #[default]
    Idle,
    Current,
    Obsolete,
}

#[derive(Default, Clone, Copy)]
pub struct HeosPlayer {
    media: MediaRequest,
    state: State,
    revision: u32,
    source: Option<i64>,
    position: Option<u32>,
    duration: Option<u32>,
    // Preserve the exact decimal spelling when matching event messages.
    pid: [u8; 20],
    size: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub state: &'static str,
    pub revision: u32,
    pub source: Option<i64>,
    pub position: Option<u32>,
    pub duration: Option<u32>,
    pub matched: bool,
}

fn field<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

fn milliseconds(query: &str, name: &str) -> Option<u32> {
    let value = field(query, name)?;
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

impl HeosPlayer {
    pub fn progress(&self) -> Option<Progress> {
        let state = match self.state {
            State::Unmatched => "NO_MATCH",
            State::Playing => "PLAYING",
            State::Paused => "PAUSED",
            State::Stopped => "STOPPED",
            State::Unknown => "UNKNOWN",
            State::Discovering => return None,
        };
        Some(Progress {
            state,
            revision: self.revision,
            matched: self.state != State::Unmatched,
            position: self.position,
            duration: self.duration,
            source: self.source,
        })
    }
    fn select<'a>(&mut self, host: &str, packet: impl Json<'a>) -> Result<Change> {
        let mut matches = packet
            .get("payload")
            .ok_or(Error::Invalid)?
            .items()
            .filter(|v| v.string("ip") == Some(host));
        if let Some(pid) = matches.next().and_then(|v| v.decimal("pid")) {
            if matches.next().is_none()
                && self.state == State::Discovering
                && (pid.parse::<i64>().is_ok() || pid.parse::<u64>().is_ok())
                && pid.len() <= self.pid.len()
            {
                self.pid[..pid.len()].copy_from_slice(pid.as_bytes());
                self.size = pid.len() as u8;
                self.state = State::Unknown;
                self.media = MediaRequest::Current;
                return Ok(Change::Subscribe);
            }
        }
        *self = Self {
            state: State::Unmatched,
            ..Default::default()
        };
        Ok(Change::Report)
    }
    pub fn accept<'a>(&mut self, host: &str, packet: impl Json<'a>) -> Result<Change> {
        let header = packet.get("heos").ok_or(Error::Invalid)?;
        let cmd = header.string("command").ok_or(Error::Invalid)?;
        let failed = header
            .get("result")
            .is_some_and(|v| v.text() != Some("success"));
        if failed && cmd != "player/get_now_playing_media" {
            return Ok(Change::Ignore);
        }
        if cmd == "player/get_players" {
            return self.select(host, packet);
        }
        if cmd == "system/register_for_change_events"
            && self.size != 0
            && header.string("result") == Some("success")
        {
            return Ok(Change::Registered);
        }
        let query = header.string("message").unwrap_or("");
        if self.size == 0
            || field(query, "pid").map(str::as_bytes) != self.pid.get(..self.size as usize)
        {
            return Ok(Change::Ignore);
        }
        match cmd {
            "player/get_play_state" | "event/player_state_changed" => {
                let old = self.state;
                self.state = match field(query, "state") {
                    Some("play") => State::Playing,
                    Some("pause") => State::Paused,
                    Some("stop") => State::Stopped,
                    _ => return Ok(Change::Ignore),
                };
                if self.state == State::Stopped
                    || old == State::Paused && self.state == State::Playing
                {
                    self.clear_position();
                }
                return Ok(Change::State);
            }
            "event/player_now_playing_progress" => {
                if self.state == State::Stopped {
                    return Ok(Change::Ignore);
                }
                let Some(n) = milliseconds(query, "cur_pos") else {
                    return Ok(Change::Ignore);
                };
                self.position = Some(n);
                self.duration = milliseconds(query, "duration").filter(|&v| v != 0);
                return Ok(Change::Position);
            }
            "event/player_now_playing_changed" => {
                self.revision = self.revision.wrapping_add(1);
                self.clear_position();
                self.source = None;
                if matches!(self.media, MediaRequest::Idle) {
                    self.media = MediaRequest::Current;
                    return Ok(Change::Refresh);
                }
                self.media = MediaRequest::Obsolete;
                return Ok(Change::AwaitMedia);
            }
            "player/get_now_playing_media" => {
                match self.media {
                    MediaRequest::Idle => return Ok(Change::Ignore),
                    MediaRequest::Obsolete => {
                        self.media = MediaRequest::Current;
                        return Ok(Change::Refresh);
                    }
                    MediaRequest::Current => self.media = MediaRequest::Idle,
                }
                if failed {
                    return Ok(Change::Ignore);
                }
                self.source = packet
                    .get("payload")
                    .and_then(|v| v.decimal("sid"))
                    .and_then(|n| n.parse().ok());
            }
            _ => return Ok(Change::Ignore),
        }
        Ok(Change::Report)
    }

    /// A state reply confirms play or pause, never a new position.
    pub fn clear_position(&mut self) {
        self.position = None;
        self.duration = None;
    }

    /// Render complete CRLF-delimited queries for one transport write.
    pub fn requests(&self, change: Change, out: &mut [u8]) -> Result<usize> {
        let mut w = Writer {
            output: out,
            len: 0,
        };
        match change {
            Change::Discover => w.write(b"heos://player/get_players\r\n")?,
            Change::Subscribe | Change::Refresh | Change::Status => {
                let pid = self
                    .pid
                    .get(..self.size as usize)
                    .filter(|p| !p.is_empty())
                    .ok_or(Error::Invalid)?;
                if change == Change::Subscribe {
                    w.write(b"heos://system/register_for_change_events?enable=on\r\n")?;
                }
                if change != Change::Refresh {
                    w.write(b"heos://player/get_play_state?pid=")?;
                    w.write(pid)?;
                    w.write(b"\r\n")?;
                }
                if change != Change::Status {
                    w.write(b"heos://player/get_now_playing_media?pid=")?;
                    w.write(pid)?;
                    w.write(b"\r\n")?;
                }
            }
            _ => {}
        }
        Ok(w.len)
    }
}

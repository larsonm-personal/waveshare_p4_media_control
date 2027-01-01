//! Cast V2 envelopes for read-only status and heartbeat traffic.
//! Parsing the JSON body is the client's responsibility.
use super::{Message, Prefix::Network32, Result, packet};

pub const PLATFORM: &[u8] = b"receiver-0";
const SENDER: &[u8] = b"sender-0";
const CONNECT: &[u8] = b"urn:x-cast:com.google.cast.tp.connection";
const HEARTBEAT: &[u8] = b"urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &[u8] = b"urn:x-cast:com.google.cast.receiver";
pub const MEDIA: &str = "urn:x-cast:com.google.cast.media";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Connect,
    Receiver(u32),
    Media(u32),
    Pong,
}

impl Request {
    pub fn send(self, target: &[u8], out: &mut [u8]) -> Result<usize> {
        packet(out, Network32, |w| {
            let topic = match self {
                Self::Connect => CONNECT,
                Self::Pong => HEARTBEAT,
                Self::Receiver(_) => RECEIVER,
                Self::Media(_) => MEDIA.as_bytes(),
            };
            w.number(1, 0)?;
            w.bytes(2, SENDER)?;
            w.bytes(3, target)?;
            w.bytes(4, topic)?;
            w.number(5, 0)?;
            match self {
                Self::Connect => w.bytes(6, br#"{"origin":{},"type":"CONNECT"}"#),
                Self::Pong => w.bytes(6, br#"{"type":"PONG"}"#),
                Self::Media(mut id) | Self::Receiver(mut id) => w.group(6, |w| {
                    let mut digits = [0; 10];
                    let mut i = digits.len();
                    loop {
                        i -= 1;
                        digits[i] = b'0' + (id % 10) as u8;
                        id /= 10;
                        if id == 0 {
                            break;
                        }
                    }
                    w.write(br#"{"requestId":"#)?;
                    w.write(&digits[i..])?;
                    w.write(br#","type":"GET_STATUS"}"#)
                }),
            }
        })
    }
}

#[derive(Clone, Copy)]
pub struct Envelope<'a> {
    pub source: &'a [u8],
    pub body: &'a [u8],
    topic: &'a [u8],
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Ignore,
    Reply,
    Closed,
    Notice,
    Receiver,
    Media,
}

impl<'a> Envelope<'a> {
    pub fn parse(raw: &'a [u8]) -> Result<Option<Self>> {
        let msg = Message(raw);
        if msg.number(5)? != 0 || !matches!(msg.bytes(3)?, SENDER | b"*") {
            return Ok(None);
        }
        Ok(Some(Self {
            source: msg.bytes(2)?,
            body: msg.bytes(6)?,
            topic: msg.bytes(4)?,
        }))
    }

    /// Heartbeats can arrive from any source. Only accept a status from
    /// the requested peer, topic, type and transaction.
    pub fn action(
        self,
        target: &[u8],
        pending: Request,
        kind: &str,
        request: Option<u32>,
    ) -> Action {
        use Action::*;
        if self.topic == HEARTBEAT && kind == "PING" {
            return Reply;
        }
        if self.topic == CONNECT
            && kind == "CLOSE"
            && (self.source == target || self.source == PLATFORM)
        {
            return Closed;
        }
        if self.source == PLATFORM
            && self.topic == RECEIVER
            && kind == "RECEIVER_STATUS"
            && matches!(request, None | Some(0))
        {
            // Unsolicited state can revoke an observation but cannot
            // satisfy either of the outstanding status requests.
            return Notice;
        }
        if self.source != target {
            return Ignore;
        }
        match pending {
            Request::Receiver(id)
                if self.topic == RECEIVER && kind == "RECEIVER_STATUS" && request == Some(id) =>
            {
                Receiver
            }
            Request::Media(id)
                if self.topic == MEDIA.as_bytes()
                    && kind == "MEDIA_STATUS"
                    && request == Some(id) =>
            {
                Media
            }
            _ => Ignore,
        }
    }
}

/// Only one application advertising the media namespace may supply
/// playback. Never expose the full receiver or application metadata.
pub struct Receiver<'a> {
    pub active: Option<bool>,
    pub standby: Option<bool>,
    pub application: Option<Application<'a>>,
}

/// A transport name may survive a change of Cast sessions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Application<'a> {
    pub session: &'a str,
    pub transport: &'a str,
}

pub fn receiver<'a>(status: impl crate::Json<'a>) -> Receiver<'a> {
    let application = || {
        let app = status.get("applications")?.only()?;
        let media = app
            .get("namespaces")?
            .items()
            .any(|ns| ns.string("name") == Some(MEDIA));
        if !media {
            return None;
        }
        let id = |name| app.string(name).filter(|s| (1..=256).contains(&s.len()));
        Some(Application {
            session: id("sessionId")?,
            transport: id("transportId")?,
        })
    };
    Receiver {
        active: status.get("isActiveInput").and_then(|v| v.boolean()),
        standby: status.get("isStandBy").and_then(|v| v.boolean()),
        application: application(),
    }
}

/// Evidence from the current Cast media item only. A selected track
/// does not prove that the player is drawing text on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Captions {
    pub listed: u8,
    pub selected: Option<u8>,
}

// Do not copy track names, languages, URLs, application data or IDs into
// the report. A missing list is different from an explicitly empty list.
fn captions<'a>(item: impl crate::Json<'a>) -> Option<Captions> {
    let tracks = item.get("media")?.get("tracks")?;
    if !tracks.array() {
        return None;
    }
    let mut ids = [0u32; 32];
    let mut count = 0;
    let mut subtitles = 0u32;
    for track in tracks.items() {
        let id = track.decimal("trackId")?.parse::<u32>().ok()?;
        if count == ids.len() || ids[..count].contains(&id) {
            return None;
        }
        ids[count] = id;
        match track.string("type")? {
            "AUDIO" | "VIDEO" => {}
            "TEXT" => match track.string("subtype")? {
                "SUBTITLES" | "CAPTIONS" => subtitles |= 1 << count,
                "CHAPTERS" | "DESCRIPTIONS" | "METADATA" => {}
                _ => return None,
            },
            _ => return None,
        }
        count += 1;
    }

    // All active IDs must resolve in this same list. A malformed
    // selection does not erase a sound inventory or imply zero active.
    let selection = || {
        let active = item.get("activeTrackIds")?;
        if !active.array() {
            return None;
        }
        let mut seen = 0u32;
        for entry in active.items() {
            let id = entry.number()?.parse::<u32>().ok()?;
            let index = ids[..count].iter().position(|&n| n == id)?;
            let bit = 1u32 << index;
            if seen & bit != 0 {
                return None;
            }
            seen |= bit;
        }
        Some((seen & subtitles).count_ones() as u8)
    };
    Some(Captions {
        listed: subtitles.count_ones() as u8,
        selected: selection(),
    })
}

pub struct Playback<'a> {
    pub captions: Option<Captions>,
    pub state: &'static str,
    pub position: Option<u32>,
    pub duration: Option<u32>,
    pub live: bool,
    pub codecs: &'a str,
}

pub fn playback<'a>(status: impl crate::Json<'a>) -> Option<Playback<'a>> {
    let item = status.only()?;
    let state = match item.string("playerState")? {
        "PLAYING" => "PLAYING",
        "BUFFERING" => "BUFFERING",
        "PAUSED" => "PAUSED",
        _ => return None,
    };
    let media = item.get("media");
    let live = media.and_then(|m| m.string("streamType")) == Some("LIVE");
    let time = |number: Option<&str>| number.and_then(|n| n.parse().ok()).and_then(milliseconds);
    Some(Playback {
        captions: captions(item),
        state,
        live,
        position: time(item.decimal("currentTime")),
        duration: if live {
            None
        } else {
            time(media.and_then(|m| m.decimal("duration")))
        },
        codecs: codecs(
            media
                .and_then(|m| m.string("contentType"))
                .unwrap_or_default(),
        ),
    })
}

/// Keep only the conventional, short ASCII codec description.
pub fn codecs(content: &str) -> &str {
    let Some((_, tail)) = content.split_once("codecs=") else {
        return "";
    };
    let text = tail.trim_start_matches([' ', '"']);
    let len = text
        .bytes()
        .take(96)
        .take_while(|b| b.is_ascii_alphanumeric() || b"._,- ".contains(b))
        .count();
    &text[..len]
}

pub fn milliseconds(seconds: f64) -> Option<u32> {
    (0.0..=2_147_483.0)
        .contains(&seconds)
        .then_some((seconds * 1000.0 + 0.5) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_and_private_metadata() {
        let mut bytes = [0; 160];
        let n = Request::Receiver(154).send(PLATFORM, &mut bytes).unwrap();
        assert_eq!(&bytes[..4], &((n - 4) as u32).to_be_bytes());
        let raw = Message(&bytes[4..n]);
        assert_eq!(raw.bytes(2).unwrap(), SENDER);
        assert_eq!(raw.bytes(3).unwrap(), PLATFORM);
        assert_eq!(raw.bytes(4).unwrap(), RECEIVER);
        assert_eq!(
            raw.bytes(6).unwrap(),
            br#"{"requestId":154,"type":"GET_STATUS"}"#
        );
        assert!(Envelope::parse(&bytes[4..n]).unwrap().is_none());
        let n = packet(&mut bytes, Network32, |w| {
            w.bytes(2, b"display")?;
            w.bytes(3, b"*")?;
            w.bytes(4, MEDIA.as_bytes())?;
            w.bytes(6, b"data")
        })
        .unwrap();
        let rx = Envelope::parse(&bytes[4..n]).unwrap().unwrap();
        assert_eq!(rx.body, b"data");
        let event = |peer: &[u8], id| rx.action(peer, Request::Media(9), "MEDIA_STATUS", Some(id));
        assert_eq!(event(b"display", 9), Action::Media);
        assert_eq!(event(b"display", 10), Action::Ignore);
        assert_eq!(event(b"other", 9), Action::Ignore);
        assert_eq!(
            rx.action(b"display", Request::Receiver(9), "RECEIVER_STATUS", Some(9)),
            Action::Ignore
        );
        assert_eq!(
            codecs("video/mp4; codecs= \"avc1.77,mp4a.40\"; title=secret"),
            "avc1.77,mp4a.40"
        );
        assert_eq!(codecs("other"), "");
        assert_eq!(milliseconds(1.2346), Some(1235));
        assert_eq!(milliseconds(-1.0), None);
        assert_eq!(milliseconds(f64::INFINITY), None);
    }
}

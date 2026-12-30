#![no_std]
#![forbid(unsafe_code)]
//! Validate one Home Assistant state response and schedule independent reads.
//! The consumer supplies parsed JSON values, the target ID and a monotonic clock.

pub mod ids;

pub const MAX_AGE_MS: u64 = 12000;
pub const MAX_ATTEMPTS: u32 = 3;
pub const FIELD_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Outcome {
    #[default]
    Pending,
    Ok,
    Retry,
    StopEntity,
    StopSession,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Http(u32),
    Invalid,
    WrongEntity,
}

impl Failure {
    pub fn outcome(self) -> Outcome {
        match self {
            Self::Invalid | Self::Http(408 | 429 | 500..) => Outcome::Retry,
            Self::WrongEntity | Self::Http(404) => Outcome::StopEntity,
            Self::Http(_) => Outcome::StopSession,
        }
    }
}

/// Read-only adapter for a validated JSON object. Missing fields and
/// mismatched primitive types return None. Never coerce strings to numbers.
pub trait Object<'a>: Copy {
    fn object(self, key: &str) -> Result<Option<Self>, Failure>;
    fn text(self, key: &str) -> Option<&'a str>;
    fn number(self, key: &str) -> Option<f64>;
    fn boolean(self, key: &str) -> Option<bool>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Media<'a> {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub updated_at: &'a str,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State<'a> {
    pub state: &'a str,
    pub source: &'a str,
    pub sound_mode: &'a str,
    pub title: &'a str,
    pub media: Option<Media<'a>>,
    pub volume: Option<f64>,
    pub muted: Option<bool>,
}

fn field<'a>(obj: impl Object<'a>, key: &str) -> &'a str {
    let text = obj.text(key).unwrap_or_default();
    let mut end = text.len().min(FIELD_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Replace control bytes with spaces before displaying a decoded field.
/// Can be applied once to the decoded string arena after extracting ranges.
pub fn sanitize(bytes: &mut [u8]) {
    for b in bytes {
        if *b < 32 {
            *b = b' ';
        }
    }
}

/// The parser is invoked only for successful reads. A server error may
/// return HTML and must not mask token or entity failures.
pub fn decode<'a, T: Object<'a>>(
    expected: &str,
    status: u32,
    parse: impl FnOnce() -> Option<T>,
) -> Result<State<'a>, Failure> {
    if status != 200 {
        return Err(Failure::Http(status));
    }
    let obj = parse().ok_or(Failure::Invalid)?;
    if obj.text("entity_id").ok_or(Failure::Invalid)? != expected {
        return Err(Failure::WrongEntity);
    }
    let mut result = State {
        state: field(obj, "state"),
        ..Default::default()
    };
    if result.state.is_empty() {
        return Err(Failure::Invalid);
    }
    let Some(a) = obj.object("attributes")? else {
        return Ok(result);
    };
    result.source = field(a, "source");
    result.sound_mode = field(a, "sound_mode_raw");
    if result.sound_mode.is_empty() {
        result.sound_mode = field(a, "sound_mode");
    }
    result.title = field(a, "media_title");
    if result.title.is_empty() {
        result.title = field(a, "app_name");
    }
    if let (Some(at), Some(end)) = (a.number("media_position"), a.number("media_duration")) {
        if at >= 0.0 && at <= end && (0.001..=f64::from(u32::MAX)).contains(&end) {
            result.media = Some(Media {
                position_ms: (at * 1000.0) as u64,
                duration_ms: (end * 1000.0) as u64,
                updated_at: field(a, "media_position_updated_at"),
            });
        }
    }
    result.volume = a.number("volume_level").filter(|v| (0.0..=1.0).contains(v));
    result.muted = a.boolean("is_volume_muted");
    Ok(result)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Update {
    pub outcome: Outcome,
    pub expired: bool,
}

/// One outstanding request per entity. Supply timestamps in milliseconds
/// from the same clock. Use the request start, not completion, for freshness.
#[derive(Clone, Copy, Debug, Default)]
pub struct Schedule {
    stamp: u64,
    next: u64,
    attempts: u32,
    outcome: Outcome,
}

impl Schedule {
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }
    pub fn next_poll(&self) -> u64 {
        self.next
    }
    pub fn sampled_at(&self) -> u64 {
        self.stamp
    }
    pub fn failures(&self) -> u32 {
        self.attempts
    }
    pub fn exhausted(&self) -> bool {
        self.attempts >= MAX_ATTEMPTS
    }
    pub fn record(&mut self, mut outcome: Outcome, started: u64, now: u64) -> Update {
        self.stamp = started;
        let expired = outcome == Outcome::Ok && now.wrapping_sub(started) >= MAX_AGE_MS;
        if expired {
            outcome = Outcome::Retry;
        }
        if outcome == Outcome::Ok {
            self.attempts = 0;
            self.next = now.saturating_add(5000);
        } else if outcome == Outcome::Retry {
            self.attempts = self.attempts.saturating_add(1);
            if self.exhausted() {
                outcome = Outcome::StopEntity;
            } else {
                self.next = now.saturating_add(if self.attempts == 1 { 2000 } else { 4000 });
            }
        }
        self.outcome = outcome;
        Update { outcome, expired }
    }

    /// Only a spent transient retry budget can be restarted manually.
    pub fn retry(&mut self) -> bool {
        if !self.exhausted() {
            return false;
        }
        self.attempts = 0;
        self.next = 0;
        self.outcome = Outcome::Pending;
        true
    }

    pub fn current(&self, now: u64) -> bool {
        self.outcome == Outcome::Ok && now.wrapping_sub(self.stamp) < MAX_AGE_MS
    }

    pub fn due(&self, now: u64) -> bool {
        !matches!(self.outcome, Outcome::StopSession | Outcome::StopEntity) && now >= self.next
    }
}

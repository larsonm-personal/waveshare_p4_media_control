//! Manual actions share wording across the device and the rehearsal.
use super::{Log, Power, power};
use media_clients::denon::Compression;
use std::fmt::{self, Write};

pub(crate) enum ButtonLabel<'a> {
    Compression(Compression),
    Outlet(&'a str, Power),
}

impl fmt::Display for ButtonLabel<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Compression(level) => write!(f, "Denon compression {}", level.label()),
            Self::Outlet(role, value) => write!(f, "HA {role} {}", power(*value)),
        }
    }
}

/// A manual control can be sent by the simulator or the live worker.
/// Format the one log entry directly, including any retry and check.
pub(crate) struct ButtonDelivery<'a> {
    pub attempt: u32,
    pub limit: u32,
    pub channel: &'a str,
    pub lost: bool,
    pub check: Option<u64>,
}

impl ButtonDelivery<'_> {
    pub fn record(&self, now: u64, log: &mut Log, target: ButtonLabel<'_>) {
        let mut line = String::with_capacity(96);
        if self.attempt > 1 {
            write!(
                line,
                "Retry {}/{}. ",
                self.attempt - 1,
                self.limit.saturating_sub(1)
            )
            .unwrap();
        }
        write!(line, "Sent {target} via {}", self.channel).unwrap();
        if self.lost {
            line.push_str(". Reply lost");
        }
        if let Some(timeout) = self.check {
            write!(line, ". Check within {timeout} ms").unwrap();
        }
        log.line(now, line);
    }
}
